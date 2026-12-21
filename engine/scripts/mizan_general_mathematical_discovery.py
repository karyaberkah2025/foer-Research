#!/usr/bin/env python3
"""Bounded, evidence-producing Lean proof search across mathematical domains.

This engine searches a finite, explicit tactic portfolio for each supplied
conjecture. A successful result is accepted only after Lean checks the theorem
with --trust=0 and its transitive axiom dependencies match MIZAN's allowlist.
It does not claim novelty or completeness of proof search.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import time
import tomllib
from pathlib import Path
from typing import Any

SCHEMA_ID = "MIZAN-GENERAL-MATHEMATICAL-DISCOVERY-v1"
REQUEST_SCHEMA_ID = "MIZAN-MATHEMATICAL-CONJECTURE-SET-v1"
DEFAULT_PROBLEMS = [
    {
        "problem_id": "nt-natural-self-divisibility",
        "domain": "number_theory",
        "statement": "∀ n : Nat, n ∣ n",
        "description": "Every natural number divides itself.",
    },
    {
        "problem_id": "alg-difference-of-squares",
        "domain": "algebra",
        "statement": "∀ a b : Int, (a + b) * (a - b) = a ^ 2 - b ^ 2",
        "description": "Difference-of-squares identity over the integers.",
    },
    {
        "problem_id": "comb-zero-binomial-coefficient",
        "domain": "combinatorics",
        "statement": "∀ n : Nat, Nat.choose n 0 = 1",
        "description": "The zeroth binomial coefficient is one.",
    },
    {
        "problem_id": "general-propositional-identity",
        "domain": "general",
        "statement": "∀ P : Prop, P → P",
        "description": "A proposition implies itself; general-purpose proof-search smoke test.",
    },
]
TACTIC_PORTFOLIOS = {
    "number_theory": ["omega", "norm_num", "simp", "decide", "aesop"],
    "algebra": ["ring", "nlinarith", "linarith", "norm_num", "simp", "aesop"],
    "combinatorics": ["simp", "omega", "norm_num", "aesop", "decide"],
    "general": ["simp", "aesop", "decide", "omega", "norm_num", "ring", "linarith", "nlinarith"],
}
FORBIDDEN_STATEMENT_TOKENS = re.compile(
    r"\b(?:by|sorry|admit|axiom|theorem|lemma|example|unsafe|run_tac|elab|macro|eval|where|termination_by)\b",
    re.IGNORECASE,
)


class DiscoveryError(ValueError):
    pass


def sha256_bytes(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def validate_problem(problem: Any) -> dict[str, str]:
    if not isinstance(problem, dict):
        raise DiscoveryError("each conjecture must be a JSON object")
    problem_id = problem.get("problem_id")
    domain = problem.get("domain")
    statement = problem.get("statement")
    if not isinstance(problem_id, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,79}", problem_id):
        raise DiscoveryError("problem_id must be 1..80 safe ASCII identifier characters")
    if domain not in TACTIC_PORTFOLIOS:
        raise DiscoveryError(f"unsupported mathematical domain: {domain!r}")
    if not isinstance(statement, str) or not statement.strip() or len(statement) > 4096:
        raise DiscoveryError("statement must be a non-empty Lean proposition expression of at most 4096 characters")
    statement = statement.strip()
    if any(ch in statement for ch in "\r\n\x00\u2028\u2029"):
        raise DiscoveryError("statement must be a single line; command injection and multiline Lean are rejected")
    if any(token in statement for token in (";", "#", "/-", "-/", "--", ":=")):
        raise DiscoveryError("statement contains a forbidden command/comment delimiter")
    if FORBIDDEN_STATEMENT_TOKENS.search(statement):
        raise DiscoveryError("statement contains a forbidden Lean command or tactic token")
    if not re.search(r"[A-Za-z0-9∀∃¬≤≥=∣∈∉∧∨→↔()+*/^<>{}:,.\[\] ]", statement):
        raise DiscoveryError("statement contains no supported Lean proposition syntax")
    return {
        "problem_id": problem_id,
        "domain": domain,
        "statement": statement,
        "description": str(problem.get("description", ""))[:500],
    }


def load_request(path: Path | None) -> list[dict[str, str]]:
    if path is None:
        raw = {"schema_id": REQUEST_SCHEMA_ID, "schema_version": 1, "problems": DEFAULT_PROBLEMS}
    else:
        raw = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(raw, dict) or raw.get("schema_id") != REQUEST_SCHEMA_ID or raw.get("schema_version") != 1:
        raise DiscoveryError(f"request must use {REQUEST_SCHEMA_ID} version 1")
    problems = raw.get("problems")
    if not isinstance(problems, list) or not 1 <= len(problems) <= 12:
        raise DiscoveryError("request must contain between 1 and 12 conjecture candidates")
    validated = [validate_problem(problem) for problem in problems]
    ids = [item["problem_id"] for item in validated]
    if len(ids) != len(set(ids)):
        raise DiscoveryError("problem_id values must be unique")
    return validated


def shutil_which(name: str) -> str | None:
    # Kept local and tiny to avoid importing a dependency for this utility.
    for directory in os.environ.get("PATH", "").split(os.pathsep):
        candidate = Path(directory) / name
        if candidate.is_file() and os.access(candidate, os.X_OK):
            return str(candidate)
    return None


def run_isolated(command: list[str], cwd: Path, timeout_seconds: int = 180) -> subprocess.CompletedProcess[str]:
    """Run Lean behind the same read-only/private-namespace Bubblewrap policy as MIZAN."""
    bwrap = shutil_which("bwrap")
    if os.environ.get("MIZAN_REQUIRE_CHECKER_SANDBOX") == "1" and not bwrap:
        raise RuntimeError("MIZAN requires Bubblewrap but bwrap is unavailable")
    if bwrap:
        home = os.environ.get("HOME", "/")
        elan_home = os.environ.get("ELAN_HOME", str(Path(home) / ".elan"))
        path = os.environ.get("PATH", "/usr/bin:/bin")
        sandbox = [
            bwrap, "--die-with-parent", "--new-session", "--unshare-net", "--unshare-pid", "--unshare-ipc",
            "--ro-bind", "/", "/", "--dev", "/dev", "--proc", "/proc",
            "--tmpfs", "/tmp", "--tmpfs", "/dev/shm", "--chdir", str(cwd.resolve()),
            "--clearenv", "--setenv", "PATH", path, "--setenv", "HOME", home,
            "--setenv", "ELAN_HOME", elan_home, "--setenv", "TMPDIR", "/tmp",
            "--setenv", "TMP", "/tmp", "--setenv", "TEMP", "/tmp",
            "--setenv", "XDG_CACHE_HOME", "/tmp", "--", *command,
        ]
    else:
        sandbox = command
    return subprocess.run(
        sandbox, cwd=cwd, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        timeout=timeout_seconds, check=False,
    )


def _dependency_paths(output: str, extension: str, lean_dir: Path) -> list[Path]:
    result: list[Path] = []
    for token in output.split():
        token = token.strip("\"' ,;")
        if not token.endswith(extension):
            continue
        candidate = Path(token)
        if not candidate.is_absolute():
            candidate = lean_dir / candidate
        candidate = candidate.resolve(strict=True)
        if not candidate.is_file():
            raise RuntimeError(f"Lean dependency is not a file: {candidate}")
        result.append(candidate)
    unique = sorted(set(result))
    if not unique:
        raise RuntimeError(f"Lean dependency output did not include {extension} paths")
    return unique


def import_closure_digest(lean_dir: Path, relative_path: str) -> dict[str, str]:
    olean = run_isolated(["lake", "env", "lean", "--deps", relative_path], lean_dir)
    source = run_isolated(["lake", "env", "lean", "--src-deps", relative_path], lean_dir)
    if olean.returncode != 0 or source.returncode != 0:
        raise RuntimeError("Lean import dependency inspection failed: " + (olean.stderr or source.stderr)[-2000:])
    olean_paths = _dependency_paths(olean.stdout, ".olean", lean_dir)
    source_paths = _dependency_paths(source.stdout, ".lean", lean_dir)
    source_paths += [lean_dir / relative_path, lean_dir / "lakefile.lean", lean_dir / "lake-manifest.json", lean_dir / "lean-toolchain"]
    source_paths = sorted({path.resolve(strict=True) for path in source_paths})

    def digest(paths: list[Path]) -> str:
        hasher = hashlib.sha256()
        for path in paths:
            try:
                label = path.relative_to(lean_dir.resolve()).as_posix()
            except ValueError:
                label = path.as_posix()
            hasher.update(label.encode("utf-8"))
            hasher.update(b"\0")
            hasher.update(path.read_bytes())
            hasher.update(b"\0")
        return hasher.hexdigest()

    return {"source_sha256": digest(source_paths), "olean_sha256": digest(olean_paths)}


def validate_axiom_dependencies(dependencies: list[str], allowed_axioms: list[str]) -> None:
    forbidden = sorted(set(dependencies) - set(allowed_axioms))
    if forbidden:
        raise RuntimeError("non-allowlisted theorem axioms: " + ", ".join(forbidden))


def parse_axiom_dependencies(stdout: str, theorem_name: str) -> list[str]:
    no_axiom = f"'{theorem_name}' does not depend on any axioms"
    marker = f"'{theorem_name}' depends on axioms:"
    matches = [line.strip() for line in stdout.splitlines() if no_axiom in line or marker in line]
    if len(matches) != 1:
        raise RuntimeError(f"expected exactly one Lean axiom report for {theorem_name}; found {len(matches)}")
    line = matches[0]
    if line.endswith(no_axiom):
        return []
    body = line.split(marker, 1)[1].strip()
    if not (body.startswith("[") and body.endswith("]")):
        raise RuntimeError(f"unrecognized Lean axiom-list format: {body}")
    names = [part.strip() for part in body[1:-1].split(",")]
    if not names or any(not name or re.search(r"\s", name) for name in names) or len(names) != len(set(names)):
        raise RuntimeError("malformed or duplicate Lean axiom names")
    return names


def run_discovery(problems: list[dict[str, str]], engine_dir: Path, output_path: Path) -> dict[str, Any]:
    lean_dir = engine_dir / "lean"
    sandbox_probe = run_isolated(["true"], lean_dir, timeout_seconds=15)
    if sandbox_probe.returncode != 0:
        raise RuntimeError(f"Lean checker sandbox preflight failed: {sandbox_probe.stderr[-2000:]}")
    toolchain = (lean_dir / "lean-toolchain").read_text(encoding="utf-8").strip()
    expected_version = toolchain.rsplit(":", 1)[-1].lstrip("v")
    version = run_isolated(["lean", "--version"], lean_dir, timeout_seconds=30)
    if version.returncode != 0:
        raise RuntimeError(f"Lean version check failed: {version.stderr[-2000:]}")
    lean_version = version.stdout.strip()
    if expected_version not in lean_version:
        raise RuntimeError(f"Lean toolchain drift: expected {expected_version}, got {lean_version}")
    config = tomllib.loads((engine_dir / "mizan.toml").read_text(encoding="utf-8"))
    allowed_axioms = config.get("lean", {}).get("allowed_axioms", [])
    if not isinstance(allowed_axioms, list) or not allowed_axioms or any(not isinstance(x, str) for x in allowed_axioms):
        raise RuntimeError("MIZAN trusted axiom allowlist is missing or malformed")

    generated_dir = lean_dir / ".mizan" / "general-mathematical-discovery"
    generated_dir.mkdir(parents=True, exist_ok=True)
    results: list[dict[str, Any]] = []
    for problem in problems:
        problem_hash = sha256_bytes((problem["problem_id"] + "\0" + problem["statement"]).encode())[:16]
        theorem_name = f"mizan_discovered_{problem_hash}"
        record: dict[str, Any] = {
            "problem_id": problem["problem_id"], "domain": problem["domain"],
            "description": problem["description"], "statement": problem["statement"],
            "status": "PROOF_SEARCH_EXHAUSTED", "theorem_name": theorem_name,
            "proof_strategy": None, "generated_lean_path": None,
            "source_artifact_path": None, "generated_lean_sha256": None, "import_closure": None,
            "axiom_dependencies": [], "diagnostics": [], "proof_attempts": [],
            "novelty_status": "NOT_ESTABLISHED_LIBRARY_OR_LITERATURE_NOVELTY_NOT_CHECKED",
        }
        for attempt, tactic in enumerate(TACTIC_PORTFOLIOS[problem["domain"]], start=1):
            relative = Path(".mizan") / "general-mathematical-discovery" / f"{problem_hash}-{attempt:02d}.lean"
            source = (
                "import Mizan\n\n"
                f"/-- Generated proof attempt for {problem['problem_id']}; source is content-addressed. -/\n"
                f"theorem {theorem_name} : {problem['statement']} := by\n"
                "  repeat intro\n"
                f"  {tactic}\n\n"
                f"#print axioms {theorem_name}\n"
            )
            full_path = lean_dir / relative
            full_path.write_text(source, encoding="utf-8")
            source_digest = sha256_bytes(source.encode("utf-8"))
            record["generated_lean_path"] = relative.as_posix()
            record["generated_lean_sha256"] = source_digest
            record["proof_strategy"] = tactic

            attempt_artifact_dir = output_path.parent / "general-mathematical-discovery" / "attempts"
            attempt_artifact_dir.mkdir(parents=True, exist_ok=True)
            attempt_artifact = attempt_artifact_dir / f"{problem_hash}-{attempt:02d}.lean"
            attempt_artifact.write_bytes(source.encode("utf-8"))
            attempt_artifact_path = attempt_artifact.relative_to(output_path.parent).as_posix()
            if sha256_bytes(attempt_artifact.read_bytes()) != source_digest:
                record["status"] = "UNKNOWN"
                record["diagnostics"].append("retained Lean attempt source digest mismatch")
                break
            attempt_record = {
                "strategy": tactic,
                "status": "RUNNING",
                "source_artifact_path": attempt_artifact_path,
                "source_sha256": source_digest,
            }
            record["proof_attempts"].append(attempt_record)
            try:
                checked = run_isolated(["lake", "env", "lean", "--trust=0", relative.as_posix()], lean_dir, timeout_seconds=180)
            except subprocess.TimeoutExpired:
                attempt_record["status"] = "UNKNOWN"
                attempt_record["failure_reason"] = "Lean checker timeout"
                record["status"] = "UNKNOWN"
                record["diagnostics"].append(f"Lean checker timeout during tactic {tactic}")
                break
            except (OSError, RuntimeError) as error:
                attempt_record["status"] = "UNKNOWN"
                attempt_record["failure_reason"] = str(error)
                record["status"] = "UNKNOWN"
                record["diagnostics"].append(str(error))
                break
            after = sha256_bytes(full_path.read_bytes())
            if after != source_digest:
                attempt_record["status"] = "UNKNOWN"
                attempt_record["failure_reason"] = "generated Lean source changed during isolated checking"
                record["status"] = "UNKNOWN"
                record["diagnostics"].append("generated Lean source changed during isolated checking")
                break
            if checked.returncode != 0:
                stdout_tail = checked.stdout[-2000:]
                stderr_tail = checked.stderr[-4000:]
                attempt_record.update({
                    "status": "REJECTED",
                    "exit_code": checked.returncode,
                    "stdout_tail": stdout_tail,
                    "stderr_tail": stderr_tail,
                })
                detail = stderr_tail.strip() or stdout_tail.strip() or "Lean returned no diagnostic output"
                record["diagnostics"].append(
                    f"{tactic}: proof attempt rejected (exit {checked.returncode}): {detail[-3000:]}"
                )
                record["proof_strategy"] = None
                continue
            try:
                dependencies = parse_axiom_dependencies(checked.stdout, theorem_name)
                validate_axiom_dependencies(dependencies, allowed_axioms)
                closure = import_closure_digest(lean_dir, relative.as_posix())
            except (OSError, RuntimeError, subprocess.TimeoutExpired) as error:
                attempt_record["status"] = "UNKNOWN"
                attempt_record["failure_reason"] = f"proof compiled but proof audit is inconclusive: {error}"
                record["status"] = "UNKNOWN"
                record["diagnostics"].append(f"proof compiled but proof audit is inconclusive: {error}")
                break
            if sha256_bytes(full_path.read_bytes()) != source_digest:
                attempt_record["status"] = "UNKNOWN"
                attempt_record["failure_reason"] = "generated Lean source digest mismatch after axiom/import audit"
                record["status"] = "UNKNOWN"
                record["diagnostics"].append("generated Lean source digest mismatch after axiom/import audit")
                break
            source_artifact_dir = output_path.parent / "general-mathematical-discovery" / "sources"
            source_artifact_dir.mkdir(parents=True, exist_ok=True)
            source_artifact = source_artifact_dir / f"{problem_hash}.lean"
            source_artifact.write_bytes(full_path.read_bytes())
            record["source_artifact_path"] = source_artifact.relative_to(output_path.parent).as_posix()
            if sha256_bytes(source_artifact.read_bytes()) != source_digest:
                record["status"] = "UNKNOWN"
                record["diagnostics"].append("retained Lean proof source artifact digest mismatch")
                break
            attempt_record["status"] = "FORMALLY_PROVEN"
            record["status"] = "FORMALLY_PROVEN"
            record["axiom_dependencies"] = dependencies
            record["import_closure"] = closure
            record["diagnostics"].append("Lean kernel checked the generated theorem with --trust=0.")
            record["diagnostics"].append("Transitive axiom dependencies are within the compiled MIZAN allowlist.")
            break
        results.append(record)

    proven = sum(item["status"] == "FORMALLY_PROVEN" for item in results)
    unknown = sum(item["status"] == "UNKNOWN" for item in results)
    report: dict[str, Any] = {
        "schema_id": SCHEMA_ID, "schema_version": 1,
        "engine": "MIZAN_GENERAL_MATHEMATICAL_DISCOVERY_V1",
        "created_at_unix_ms": int(time.time() * 1000),
        "lean_version": lean_version,
        "checker_isolation": "BWRAP_READ_ONLY_FILESYSTEM_PRIVATE_NET_PID_IPC_AND_SHM" if shutil_which("bwrap") else "PROCESS_ONLY_SAME_USER",
        "allowed_axioms": allowed_axioms,
        "input_problem_count": len(results), "formally_proven_count": proven,
        "proof_search_exhausted_count": sum(item["status"] == "PROOF_SEARCH_EXHAUSTED" for item in results),
        "unknown_count": unknown,
        "status": "MATHEMATICAL_DISCOVERY_COMPLETED" if unknown == 0 else "MATHEMATICAL_DISCOVERY_PARTIAL",
        "human_review_status": "PENDING_HUMAN_REVIEW",
        "human_disposition_status": "PENDING_OPTIONAL_HUMAN_DISPOSITION",
        "exploration_authorization_required": False,
        "human_acceptance": "NOT_GRANTED",
        "results": results,
        "claim_boundary": [
            "Proof search is bounded to the explicit tactic portfolio for each declared domain.",
            "FORMALLY_PROVEN means Lean kernel acceptance of the exact generated proposition, not theorem novelty.",
            "Proof search exhaustion is not a counterexample and does not imply a conjecture is false.",
            "Finite observations do not establish a unique general law without additional assumptions.",
            "Human acceptance remains separate from formal proof verification.",
        ],
    }
    canonical = json.dumps(report, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")
    report["report_sha256"] = sha256_bytes(canonical)
    output_path.parent.mkdir(parents=True, exist_ok=True)
    output_path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    return report


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, help="MIZAN-MATHEMATICAL-CONJECTURE-SET-v1 JSON")
    parser.add_argument("--output", type=Path, default=Path(".mizan/general-mathematical-discovery.json"))
    parser.add_argument("--self-test", action="store_true", help="run the three cross-domain Lean benchmark conjectures")
    args = parser.parse_args(argv)
    try:
        if args.self_test and args.input is not None:
            raise DiscoveryError("--self-test and --input are mutually exclusive")
        problems = load_request(args.input)
        report = run_discovery(problems, Path(__file__).resolve().parents[1], args.output)
        print(json.dumps({
            "status": report["status"],
            "formally_proven_count": report["formally_proven_count"],
            "proof_search_exhausted_count": report["proof_search_exhausted_count"],
            "unknown_count": report["unknown_count"],
            "report_sha256": report["report_sha256"],
        }, indent=2))
        return 0 if report["unknown_count"] == 0 and report["formally_proven_count"] >= 1 else 1
    except (DiscoveryError, OSError, RuntimeError, json.JSONDecodeError, subprocess.TimeoutExpired) as error:
        print(f"mathematical discovery failed closed: {error}", file=sys.stderr)
        return 2

if __name__ == "__main__":
    raise SystemExit(main())
