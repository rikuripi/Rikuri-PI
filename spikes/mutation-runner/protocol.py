"""Frozen preparation identity and fail-closed evidence validation.

Module imports perform no network, container or tool operation.
"""
from datetime import datetime
import json
import re

BASE = "428cc7a80d185d6dadd32bf11cdf3f493f936323"
TARGET = "5fc803a9b632995f4ec3cfed2676672de2477229"
MERGE = "13fc89e5bd6a3a9acbdc4c5448ee65d442e63699"
IMAGE = "docker.io/library/rust@sha256:f31fa9eaac4e417505e10009786ec0c636558e02dff3fa662cc92c10894ba065"
IMAGE_CONFIG = "sha256:b8b264f0d1c889fe9510197a0b16a85d06685b2d112bb4115f7b33072ce46ec4"
TOOL_URL = "https://github.com/sourcefrog/cargo-mutants/releases/download/v27.1.0/cargo-mutants-x86_64-unknown-linux-gnu.tar.gz"
TOOL_SIZE = 3233206
TOOL_SHA = "dfe6dc37d0342c891d2829b5a695aa57c2d0edecef7e7d0399a30cc6e206411e"
ELF_SIZE = 9640208
ELF_SHA = "f985f265ee3ea3e453aa98b04c52134953911f692f8ce8abf137f3873202a2d0"
TASK = "S00.12-E2-mutation"
AUTHORIZATION = "verify-reviewed-pr58"
MEMORY = 12 * 1024**3
WORK_BYTES = 10 * 1024**3
PIDS = 512
CPUS = 4


def loads(raw):
    def pairs(items):
        result = dict(items)
        if len(result) != len(items):
            raise ValueError('duplicate JSON key')
        return result
    def constant(value):
        raise ValueError('nonfinite JSON value')
    return json.loads(raw, object_pairs_hook=pairs, parse_constant=constant)


def validate_capacity(total, available, cpus, public):
    if (public is not True or any(type(v) is not int for v in (total, available, cpus))
            or total < 14 * 1024**3 or available < 13 * 1024**3 or cpus < CPUS):
        raise ValueError('standard public hosted capacity insufficient; no fallback')


def validate_pr(pr):
    expected = {"state": "MERGED", "headRefOid": TARGET, "baseRefOid": BASE,
                "baseRefName": "main", "mergeCommit": {"oid": MERGE}}
    if not isinstance(pr, dict) or pr.get("isDraft") is not False or any(pr.get(k) != v for k, v in expected.items()):
        raise ValueError("frozen merged PR identity refused")


def approved_context(env):
    expected = {
        "GITHUB_ACTIONS": "true", "CI": "true", "RUNNER_ENVIRONMENT": "github-hosted",
        "RUNNER_OS": "Linux", "RUNNER_ARCH": "X64", "GITHUB_ACTOR": "rikuripi",
        "GITHUB_REPOSITORY": "rikuripi/Rikuri-PI", "GITHUB_EVENT_NAME": "workflow_dispatch",
        "GITHUB_REF": "refs/heads/main", "GITHUB_RUN_ATTEMPT": "1",
        "GITHUB_WORKFLOW_REF": "rikuripi/Rikuri-PI/.github/workflows/mutation-verification.yml@refs/heads/main",
        "MUTATION_AUTHORIZATION": AUTHORIZATION,
    }
    if (any(env.get(k) != v for k, v in expected.items())
            or not re.fullmatch(r"[0-9]+", env.get("GITHUB_RUN_ID", ""))
            or not re.fullmatch(r"[0-9a-f]{40}", env.get("GITHUB_SHA", ""))):
        raise ValueError("host context refused")
    return env["GITHUB_RUN_ID"] + ":1"


def validate_resources(receipt):
    try:
        memory = dict(line.split() for line in receipt['memory_events'].splitlines())
        pids = dict(line.split() for line in receipt['pids_events'].splitlines())
        peak = int(receipt['memory_peak'])
        free = receipt['work_free_after']
        if (int(memory['oom']) != 0 or int(memory['oom_kill']) != 0 or int(pids['max']) != 0
                or not 0 < peak <= MEMORY or type(free) is not int or free < 256 * 1024**2):
            raise ValueError('resource exhaustion; evidence not accepted')
    except (KeyError, TypeError, AttributeError, ValueError) as error:
        raise ValueError('resource evidence incomplete or exhausted') from error


def validate_outcomes(report, mutants, exit_code, changed_files):
    """Validate the pinned v27.1 schema; never turn tool evidence into approval."""
    if not isinstance(report, dict) or report.get("cargo_mutants_version") != "27.1.0":
        raise ValueError("wrong-version report")
    try:
        start = datetime.fromisoformat(report["start_time"].replace("Z", "+00:00"))
        end = datetime.fromisoformat(report["end_time"].replace("Z", "+00:00"))
        if start.tzinfo is None or end.tzinfo is None or end < start:
            raise ValueError("invalid completion time")
    except (KeyError, TypeError, AttributeError, ValueError) as error:
        raise ValueError("incomplete completion timestamps") from error
    if not isinstance(mutants, list) or not mutants:
        raise ValueError("no generated mutants")
    if not all(isinstance(m, dict) for m in mutants):
        raise ValueError("invalid mutant collection")
    fields = {'name', 'package', 'file', 'function', 'span', 'replacement', 'genre'}
    if any(set(m) != fields | {'diff'} or not isinstance(m['diff'], str) or not m['diff'] for m in mutants):
        raise ValueError('pinned mutants.json schema mismatch')
    # Only to_json's documented diff is metadata; preserve all seven identity fields.
    keys = [json.dumps({k: v for k, v in m.items() if k != 'diff'}, sort_keys=True, allow_nan=False) for m in mutants]
    if len(set(keys)) != len(keys) or any(m.get("file") not in changed_files for m in mutants):
        raise ValueError("duplicate or out-of-scope mutant")
    outcomes = report.get("outcomes", [])
    if not isinstance(outcomes, list) or not all(isinstance(o, dict) for o in outcomes):
        raise ValueError("invalid outcome collection")
    baseline = [o for o in outcomes if o.get("scenario") == "Baseline"]
    if len(baseline) != 1 or baseline[0].get("summary") != "Success":
        raise ValueError("baseline did not succeed")
    counts = dict(caught=0, missed=0, timeout=0, unviable=0)
    labels = {"CaughtMutant": "caught", "MissedMutant": "missed", "Timeout": "timeout", "Unviable": "unviable"}
    observed = []
    for outcome in outcomes:
        phases = outcome.get("phase_results", [])
        if not isinstance(phases, list) or not phases or not all(isinstance(item, dict) for item in phases):
            raise ValueError("missing phase evidence")
        if outcome in baseline:
            if phases[-1].get("phase") != "Test" or any(p.get("process_status") != "Success" for p in phases):
                raise ValueError("baseline lacks successful tests")
            continue
        scenario = outcome.get("scenario")
        if not isinstance(scenario, dict) or set(scenario) != {"Mutant"}:
            raise ValueError("unknown scenario")
        if not isinstance(scenario["Mutant"], dict) or set(scenario["Mutant"]) != fields:
            raise ValueError("pinned outcome mutant schema mismatch")
        observed.append(json.dumps(scenario["Mutant"], sort_keys=True, allow_nan=False))
        label = outcome.get("summary")
        if label not in labels:
            raise ValueError("unknown mutant outcome")
        counts[labels[label]] += 1
        last = phases[-1]
        status = last.get("process_status")
        if label in {"CaughtMutant", "MissedMutant"}:
            if last.get("phase") != "Test":
                raise ValueError("mutant never reached tests")
            if label == "CaughtMutant" and not (isinstance(status, dict) and set(status) == {"Failure"} and type(status["Failure"]) is int and status["Failure"] > 0):
                raise ValueError("caught mutant lacks test failure")
            if label == "MissedMutant" and status != "Success":
                raise ValueError("inconsistent missed outcome")
        if label == "Timeout" and status != "Timeout":
            raise ValueError("inconsistent timeout")
        if label == "Unviable" and (last.get("phase") not in {"Build", "Check"} or not isinstance(status, dict) or set(status) != {"Failure"}):
            raise ValueError("inconsistent unviable outcome")
    if sorted(observed) != sorted(keys):
        raise ValueError("missing or duplicate mutant outcomes")
    expected = {**counts, "total_mutants": len(mutants), "success": 0}
    if any(type(report.get(k)) is not int or report[k] != v for k, v in expected.items()):
        raise ValueError("counter mismatch")
    expected_exit = 3 if counts["timeout"] else 2 if counts["missed"] else 0
    if type(exit_code) is not int or exit_code != expected_exit:
        raise ValueError("exit code mismatch")
    return {**counts, "total_mutants": len(mutants), "complete": True,
            "usable_for_review": counts["caught"] + counts["missed"] > 0,
            "unviable_review_required": counts["unviable"] > 0,
            "automatic_approval": False}
