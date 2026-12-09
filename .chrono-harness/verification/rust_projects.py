"""Bind production Rust contracts to the strict proofs run by the registered plans."""
from hashlib import sha256
import json
import subprocess
import sys
from pathlib import Path

from rust_source import check_source, inspect_source


POLICY_TEST = "test:rust-proof-policy-tests"
BOUNDARIES = ".chrono-harness/verification/rust-boundaries.json"
PARTIAL_VERIFICATION = {
    "--verify-root", "--verify-module", "--verify-only-module", "--verify-function",
    "--no-verify", "--no-lifetime", "--no-erasure-check",
}
# One-time snapshot of production functions predating this policy. It is never refreshed.
LEGACY_SHA256 = "de1beae914d9f868cb60e53d176fbbe7a3a5176ba26da466472d76695bce38e2"


def production_units(projects, filemap):
    units = [(p, p.get("test_project")) for p in projects["projects"] if p["kind"] == "production"]
    units.extend((s, s.get("test_script")) for s in projects["scripts"] if "tests_for" not in s)
    rust_files = [f for f in filemap["files"] if f["surface"] == "product" and f["path"].endswith(".rs")]
    for unit, test in units:
        runtime = {"kind": "runtime-input", "to": "project:" + unit["id"]}
        verifies_rust = any(a["tool"] == "verus" for a in unit["actions"].values())
        files = [f for f in rust_files if runtime in f["edges"] or (
            (unit["language"] == "rust" or verifies_rust)
            and (f["owner"] == unit["id"] or f["path"] == unit.get("path")))]
        if files or unit["language"] == "rust" or verifies_rust:
            yield unit, test, files


def production_sources(projects, filemap):
    return {f["path"]: f for _, _, files in production_units(projects, filemap) for f in files}.values()


def missing_proofs(projects, filemap, boundaries, read_source):
    checked_paths = set()
    for unit, test, files in production_units(projects, filemap):
        if not test:
            yield f"{unit['id']}: register the test plan that runs its Verus actions"
            continue
        target = "test:" + test
        operations = set(filemap["execution_plans"].get(target, {}).get("operations", []))
        actions = {a["operation"]: a for a in unit["actions"].values() if a["tool"] == "verus"}
        bound = set()
        for file in files:
            path = file["path"]
            location = f"{unit['id']} ({path})"
            for required in (target, POLICY_TEST):
                if {"kind": "test-execution", "to": required} not in file["edges"]:
                    yield f"{location}: missing test-execution edge to {required}"
            proof = file.get("verification", {})
            roots = proof["roots"] if proof.get("role") == "program" else []
            if proof.get("role") == "program" and not roots:
                yield f"{location}: register a production Verus root"
            for root in roots:
                operation = root["operation"]
                bound.add(operation)
                if operation not in actions:
                    yield f"{location}: {operation} requires a Verus action on {unit['id']}"
                elif operation not in operations:
                    yield f"{location}: schedule {operation} in {target}"
                else:
                    # The harness checks each source against the compiler's dep-info for
                    # this root. An out-of-line module may share its crate root's action.
                    args = actions[operation]["argv"]
                    if not {"--no-cheating", "--no-external-by-default"}.issubset(args):
                        yield f"{location}: {operation} must use both strict Verus flags"
                    for arg in args:
                        if arg.partition("=")[0] in PARTIAL_VERIFICATION:
                            yield f"{location}: {operation}: {arg} restricts production verification"
                    if [arg for arg in args if arg.endswith(".rs")] != [root["path"]]:
                        yield f"{location}: {operation} must compile its declared root {root['path']}"
            checked_paths.add(path)
            source = read_source(path)
            exemptions = dict(boundaries["legacy"].get(path, {}))
            adapters = boundaries["adapters"].get(path, {})
            if adapters:
                functions = {f.name: f for f in inspect_source(path, source)}
            for name, adapter in adapters.items():
                if not isinstance(adapter.get("reason"), str) or not adapter["reason"].strip():
                    yield f"{location}: explain the external boundary of {name}"
                elif name not in functions or functions[name].has_contract:
                    yield f"{location}: remove unused adapter entry {name}"
                elif adapter["fingerprint"] != functions[name].fingerprint:
                    yield f"{location}: adapter fingerprint no longer matches {name}"
                else:
                    exemptions[name] = adapter["fingerprint"]
            yield from check_source(path, source, bool(roots), exemptions)
        if not bound:
            yield f"{unit['id']}: register a production Verus root"
        for operation in sorted(actions.keys() - bound):
            yield f"{unit['id']}: bind {operation} to a production source in FILEMAP"
    for path in sorted(boundaries["adapters"].keys() - checked_paths):
        yield f"{path}: adapter entries must refer to a registered production Rust source"
    for file in filemap["files"]:
        path = file["path"]
        if file["surface"] == "product" and path.endswith(".rs") and path not in checked_paths:
            yield f"{path}: register the production owner or runtime-input edge to its project"


def check_legacy_snapshot(boundaries):
    legacy = json.dumps(boundaries["legacy"], sort_keys=True, separators=(",", ":")).encode()
    if sha256(legacy).hexdigest() != LEGACY_SHA256:
        raise ValueError(f"{BOUNDARIES}: the pre-existing Rust function snapshot is immutable")


def read(path):
    return json.loads(Path(path).read_text(encoding="utf-8"))


def registered_view(config):
    registries = config["registries"]
    filemap = Path(registries["filemap"])
    projects = Path(registries["projects"])
    paths = [projects, filemap, *sorted(filemap.parent.glob("filemap.*.json"))]
    request = {"path": str(filemap), "projects_path": str(projects),
               "documents": {str(path): read(path) for path in paths}}
    tool = next(t["program"] for t in config["tools"] if t["id"] == "chrono-judge-registration")
    result = subprocess.run([tool, "filemap-view-v1"], input=json.dumps(request),
                            capture_output=True, text=True, check=False)
    if result.returncode:
        raise ValueError(f"{tool} filemap-view-v1 exited {result.returncode}: {result.stderr.strip()}")
    return json.loads(result.stdout)


def main():
    view = registered_view(read(".chrono-harness/config.json"))
    boundaries = read(BOUNDARIES)
    check_legacy_snapshot(boundaries)
    missing = list(missing_proofs(view["projects"], view["filemap"], boundaries,
                                  lambda path: Path(path).read_bytes()))
    for diagnostic in missing:
        print(diagnostic, file=sys.stderr)
    return bool(missing)


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (OSError, ValueError, KeyError) as error:
        sys.exit(str(error))
