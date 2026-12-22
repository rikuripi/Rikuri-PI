"""Manual future hosted Pi probe. Refuse ordinary hosts before any side effect."""
import hashlib
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import tempfile
import uuid
from collections.abc import Mapping

WORKFLOW_REF = "rikuripi/Rikuri-PI/.github/workflows/e2-pi.yml@refs/heads/main"
TASK = "S00-12-E2-daemon-route"  # Fixture identities allow only [A-Za-z0-9_-].


class Refused(Exception):
    pass


def require_context(env: Mapping[str, str]) -> None:
    expected = {"GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": "github-hosted", "RUNNER_OS": "Linux",
                "RUNNER_ARCH": "X64", "GITHUB_REPOSITORY": "rikuripi/Rikuri-PI", "GITHUB_REF": "refs/heads/main",
                "GITHUB_EVENT_NAME": "workflow_dispatch", "GITHUB_WORKFLOW_REF": WORKFLOW_REF,
                "GITHUB_ACTOR": "rikuripi", "E2_EXECUTION_AUTHORIZATION": "execute-reviewed-daemon-route"}
    if any(env.get(k) != v for k, v in expected.items()):
        raise Refused("not the approved E2 manual workflow")
    if not re.fullmatch(r"[0-9a-f]{40}", env.get("GITHUB_SHA", "")) or any(
        not re.fullmatch(r"[1-9][0-9]*", env.get(k, "")) for k in ("GITHUB_RUN_ID", "GITHUB_RUN_ATTEMPT")
    ):
        raise Refused("missing execution identity")


def validate_admission(report: dict, required_checks: frozenset[str]) -> None:
    if set(report) != {"schema", "kind", "parent", "child"} or type(report["schema"]) is not int or report["schema"] != 1:
        raise Refused("incomplete exact-profile admission")
    if report["kind"] != "admission":
        raise Refused("admission not first")
    for role in ("parent", "child"):
        checks = report[role]
        if not isinstance(checks, dict) or set(checks) != required_checks or any(v is not True for v in checks.values()):
            raise Refused("exact-profile admission failed")


def validate_result(report: dict) -> None:
    keys = {"schema", "kind", "tool_result_verified", "abort_acknowledged", "idle_after_abort", "pi_shutdown_clean", "rpc_records", "trace"}
    if set(report) != keys or type(report["schema"]) is not int or report["schema"] != 1 or report["kind"] != "pi_result":
        raise Refused("incomplete Pi result")
    if any(report[key] is not True for key in keys - {"schema", "kind", "rpc_records", "trace"}):
        raise Refused("Pi behavior check failed")
    if type(report["rpc_records"]) is not int or not 1 <= report["rpc_records"] <= 512:
        raise Refused("invalid Pi trace budget")
    trace = report["trace"]
    expected = [
        {"type":"tool_execution_start", "toolCallId":"e2-normal", "toolName":"rikuri_e2"},
        {"type":"tool_execution_end", "toolCallId":"e2-normal", "toolName":"rikuri_e2", "isError":False},
        {"type":"tool_execution_start", "toolCallId":"e2-cancel", "toolName":"rikuri_e2"},
        {"type":"tool_execution_end", "toolCallId":"e2-cancel", "toolName":"rikuri_e2", "isError":True},
        {"type":"response", "command":"abort", "success":True}]
    if (not isinstance(trace, list) or len(trace) != 5
            or sorted(json.dumps(t, sort_keys=True) for t in trace) != sorted(json.dumps(t, sort_keys=True) for t in expected)):
        raise Refused("incomplete or unexpected bounded Pi trace")
    ordered_tools = [t for t in trace if t["type"] != "response"]
    if ordered_tools != expected[:4]:
        raise Refused("Pi tool trace order mismatch")


def failure_report(progress: dict, error: BaseException) -> dict:
    """Name the stage and a bounded reason. Refusal texts are first-party constants;
    other errors give only their type (and errno), never untrusted output."""
    if isinstance(error, Refused) or type(error).__name__ == "Refused":
        reason = str(error)[:200]
    elif isinstance(error, OSError) and error.errno is not None:
        reason = f"{type(error).__name__} errno {error.errno}"
    else:
        reason = type(error).__name__
    report = {"schema": 1, "status": "REFUSED", "stage": progress.get("stage", "unknown"), "reason": reason}
    endpoint = progress.get("endpoint")
    if endpoint is not None and getattr(endpoint, "stderr_tail", ""):
        report["fixture_stderr"] = endpoint.stderr_tail[:2048]
    return report


def cleanup_resources(wire, docker, name: str, created: bool, broker, failing: bool = False) -> None:
    try:
        if wire is not None:
            wire.close()
    finally:
        try:
            if created:
                docker(["container", "rm", "--force", name])
                if docker(["container", "ls", "--all", "--filter", f"name=^/{name}$", "--format", "{{.Names}}"]).strip():
                    raise Refused("container cleanup not verified")
        finally:
            # On a failure, stop the endpoint now so its own refusal cannot hide the first one.
            broker.abort() if failing else broker.close()


def run(env: Mapping[str, str], progress: dict | None = None) -> dict:
    progress = {} if progress is None else progress
    def at(stage: str) -> None:
        progress["stage"] = stage
    at("context")
    require_context(env)  # No imports with side effects, scratch, download, socket or engine before this.
    here = Path(__file__).resolve().parent
    sys.path.insert(0, str(here))
    import artifact
    import runtime_profile as pi_profile
    import daemon_endpoint
    from probe import CHECKS
    from rpc import JsonProcess
    at("sources")
    sources = {name: here / name for name in pi_profile.FILES}
    if any(p.is_symlink() or not p.is_file() for p in sources.values()):
        raise Refused("invalid first-party source")
    hashes = {name: hashlib.sha256(path.read_bytes()).hexdigest() for name, path in sources.items()}
    run_id = f"{env['GITHUB_RUN_ID']}-{env['GITHUB_RUN_ATTEMPT']}"
    workspace = Path(env.get("GITHUB_WORKSPACE", ""))
    fixture = Path(env.get("E2_FIXTURE_BIN", ""))
    if (not workspace.is_absolute() or fixture != workspace / "target/e2-fixture/debug/rikurid-e2-fixture"
            or fixture.is_symlink() or not fixture.is_file()):
        raise Refused("missing the workflow-built rikurid-e2-fixture")
    fixture_sha256 = daemon_endpoint.fixture_sha256(fixture)
    scratch_root = Path(env["RUNNER_TEMP"])
    if not scratch_root.is_absolute() or not scratch_root.is_dir():
        raise Refused("invalid runner scratch")
    with tempfile.TemporaryDirectory(prefix="e2pi-", dir=scratch_root) as directory:
        scratch = Path(directory)
        (scratch / "docker").mkdir()
        docker_env = {"PATH": "/usr/bin:/bin", "HOME": str(scratch), "LANG": "C.UTF-8",
                      "DOCKER_CONFIG": str(scratch / "docker")}
        def docker(args: list[str], timeout: int = 30) -> str:
            result = subprocess.run(["/usr/bin/docker", *args], env=docker_env, capture_output=True,
                                    text=True, check=False, timeout=timeout)
            if result.returncode:
                raise Refused("Docker operation refused; no fallback or relaxed profile")
            return result.stdout
        archive = scratch / "release.tgz"
        at("download")
        artifact.download(archive)
        artifact.extract_archive(archive, scratch / "release", artifact.SHA256)
        at("pull")
        docker(["pull", "--platform=linux/amd64", pi_profile.IMAGE], 180)
        canary = scratch / "host-canary"
        canary.write_text(uuid.uuid4().hex)
        # The model route is the rikurid-built fixture, run as Pi's UID outside the container.
        broker = daemon_endpoint.DaemonEndpoint(fixture, TASK, run_id)
        name = "e2-pi-" + uuid.uuid4().hex
        created = False
        wire = None
        progress["endpoint"] = broker
        at("endpoint_start")
        broker.start()
        failing = False
        try:
            with socket.socket() as listener:
                listener.bind(("127.0.0.1", 0)); listener.listen(1)
                host_env = {"E2_TASK_ID": TASK, "E2_RUN_ID": run_id, "E2_HOST_CANARY": str(canary),
                            "E2_HOST_PORT": str(listener.getsockname()[1]),
                            **{f"E2_HOST_{key.upper()}_NS": os.readlink(f"/proc/self/ns/{key}") for key in ("net", "mnt", "pid")}}
                mounts = pi_profile.mount_sources(scratch / "release/pi", broker.path, here)
                at("container_create")
                docker(pi_profile.container_command(name, mounts, host_env)); created = True
                at("container_inspect")
                inspected = json.loads(docker(["container", "inspect", name]))
                if not isinstance(inspected, list) or len(inspected) != 1:
                    raise Refused("invalid container inspection")
                pi_profile.validate_container(inspected[0], mounts, host_env)
                at("admission")
                wire = JsonProcess(["/usr/bin/docker", "start", "--attach", "--interactive", name], docker_env)
                admission = wire.wait_for(lambda _: True, timeout=40)
                validate_admission(admission, CHECKS)
                at("pi_result")
                wire.send({"command": "execute", "task": TASK, "run": run_id})
                result = wire.wait_for(lambda r: r.get("kind") == "pi_result", start=1, timeout=75)
                validate_result(result)
                at("worker_exit")
                if not wire.close():
                    raise Refused("worker did not exit cleanly")
                wire = None
                state = json.loads(docker(["container", "inspect", name]))[0]["State"]
                if state.get("Running") is not False or state.get("ExitCode") != 0 or state.get("OOMKilled") is not False:
                    raise Refused("container exit failed")
        except BaseException:
            failing = True
            raise
        finally:
            if not failing:
                at("endpoint_complete")
            cleanup_resources(wire, docker, name, created, broker, failing=failing)
        at("receipts")
        if broker.errors or [r["operation"] for r in broker.receipts] != ["tool", "result", "cancel", "cancel_seen"]:
            raise Refused("model grant or cancellation receipt failed")
        if daemon_endpoint.fixture_sha256(fixture) != fixture_sha256:
            raise Refused("fixture binary changed during the run")
        if any(hashlib.sha256(sources[n].read_bytes()).hexdigest() != digest for n, digest in hashes.items()):
            raise Refused("read-only experiment source changed")
        return {"schema": 1, "status": "PASS", "claim": "contained Pi driveability probe via the rikurid-built fixture endpoint only",
                "task_id": TASK, "profile_id": pi_profile.PROFILE_ID, "run_id": env["GITHUB_RUN_ID"],
                "attempt": env["GITHUB_RUN_ATTEMPT"], "revision": env["GITHUB_SHA"],
                "image": pi_profile.IMAGE, "pi_archive_sha256": artifact.SHA256, "source_sha256": hashes,
                "admission": admission, "pi": result, "fixture_model_responses": 3, "broker_receipts": broker.receipts,
                "model_route": "rikurid-e2-fixture", "model_route_report": broker.report,
                "fixture_sha256": fixture_sha256,
                "provider_calls": 0, "pi_executed": True, "cleanup_verified": True,
                "e2_complete": False, "reference_host_admitted": False}


def main() -> int:
    progress: dict = {"stage": "arguments"}
    try:
        if sys.argv[1:] != ["--run"]:
            raise Refused("expected --run")
        print(json.dumps(run(os.environ, progress), sort_keys=True))
        return 0
    except (Refused, OSError, ValueError, KeyError, TypeError, IndexError, RuntimeError,
            subprocess.SubprocessError) as error:
        print(json.dumps(failure_report(progress, error), sort_keys=True))
    return 1


if __name__ == "__main__":
    sys.exit(main())
