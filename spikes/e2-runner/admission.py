"""Manual, disposable E2 runner admission; never Pi or production qualification."""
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
from typing import Any

IMAGE = "docker.io/library/python@sha256:1475c4f5b6bcb7d35e57661d6f5d7429ec4041275633c15f2b49350ac898276d"
IMAGE_CONFIG_ID = "sha256:f4a31709c79ea38eafccf1234211e87d36625b5f9752d3df28319b43b48c0f23"
TMPFS = {
    "/grant": "rw,noexec,nosuid,nodev,size=1m,mode=0700,uid=65532,gid=65532",
    "/tmp": "rw,noexec,nosuid,nodev,size=16m,mode=1777",
}
HOST_ENV_KEYS = frozenset({"E2_HOST_CANARY", "E2_HOST_PORT", "E2_HOST_NET_NS", "E2_HOST_MNT_NS", "E2_HOST_PID_NS"})
ENV_KEYS = HOST_ENV_KEYS | {"PATH", "LANG", "GPG_KEY", "PYTHON_VERSION", "PYTHON_SHA256", "HOME", "HOSTNAME"}

WORKFLOW_REF = "rikuripi/Rikuri-PI/.github/workflows/e2-runner-admission.yml@refs/heads/main"


class Refused(Exception):
    """Fail closed without printing uncontrolled worker output."""


def require_context(env: Mapping[str, str]) -> None:
    expected = {
        "GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": "github-hosted",
        "RUNNER_OS": "Linux", "RUNNER_ARCH": "X64",
        "GITHUB_REPOSITORY": "rikuripi/Rikuri-PI", "GITHUB_REF": "refs/heads/main",
        "GITHUB_EVENT_NAME": "workflow_dispatch", "GITHUB_WORKFLOW_REF": WORKFLOW_REF,
    }
    if any(env.get(key) != value for key, value in expected.items()):
        raise Refused("not the approved manual hosted workflow")


def container_command(name: str, payload: Path, host_env: Mapping[str, str]) -> list[str]:
    if set(host_env) != HOST_ENV_KEYS or not payload.is_absolute() or "," in str(payload):
        raise Refused("invalid probe inputs")
    command = [
        "create", "--name", name, "--platform=linux/amd64", "--pull=never",
        "--network=none", "--read-only", "--user=65532:65532", "--cap-drop=ALL",
        "--security-opt=no-new-privileges=true", "--security-opt=apparmor=docker-default",
        "--ipc=none", "--pids-limit=64", "--memory=128m", "--memory-swap=128m", "--cpus=1",
        "--ulimit=nofile=64:64", "--workdir=/grant",
        "--mount", f"type=bind,src={payload},dst=/probe/payload.py,readonly",
        "--env=HOME=/tmp",
    ]
    for destination, options in TMPFS.items():
        command.extend(["--tmpfs", f"{destination}:{options}"])
    for key, value in sorted(host_env.items()):
        command.append(f"--env={key}={value}")
    return command + [IMAGE, "python3", "-I", "-B", "/probe/payload.py"]


def validate_container(data: dict[str, Any], payload: Path) -> None:
    expected_host = {
        "NetworkMode": "none", "ReadonlyRootfs": True, "Privileged": False,
        "CapDrop": ["ALL"], "CapAdd": None,
        "PidsLimit": 64, "Memory": 134217728, "MemorySwap": 134217728, "NanoCpus": 1000000000,
        "PidMode": "", "IpcMode": "none", "UTSMode": "", "Devices": [], "DeviceRequests": None,
        "Binds": None, "VolumesFrom": None, "GroupAdd": None, "Tmpfs": TMPFS,
    }
    try:
        host, config, mounts = data["HostConfig"], data["Config"], data["Mounts"]
        valid = data["Image"] == IMAGE_CONFIG_ID and config["Image"] == IMAGE
        valid = valid and config["User"] == "65532:65532" and not config.get("Entrypoint")
        valid = valid and config["Cmd"] == ["python3", "-I", "-B", "/probe/payload.py"]
        valid = valid and all(host.get(key) == value for key, value in expected_host.items())
        security = set(host["SecurityOpt"])
        valid = valid and security in (
            {"no-new-privileges=true", "apparmor=docker-default"},
            {"no-new-privileges", "apparmor=docker-default"},
        )
        keys = [item.split("=", 1)[0] for item in config["Env"]]
        required = ENV_KEYS - {"HOSTNAME"}
        valid = valid and required <= set(keys) <= ENV_KEYS and len(keys) == len(set(keys))
        valid = valid and len(mounts) == 1 and all(
            mounts[0].get(key) == value for key, value in {
                "Type": "bind", "Source": str(payload), "Destination": "/probe/payload.py", "RW": False,
            }.items()
        )
    except (KeyError, TypeError, AttributeError, IndexError):
        valid = False
    if not valid:
        raise Refused("container profile mismatch; container not started")


CHECKS = frozenset({
    "unprivileged", "empty_capabilities", "no_new_privileges", "seccomp_filter",
    "apparmor_enforcing", "separate_namespaces", "environment_allowlist",
    "grant_read_write", "root_read_only", "probe_read_only", "host_file_unreadable",
    "external_network_denied", "metadata_network_denied", "host_loopback_unreachable", "resource_limits",
})


def validate_report(report: object) -> None:
    if not isinstance(report, dict) or set(report) != {"schema", "parent", "child"}:
        raise Refused("incomplete runtime report")
    if type(report["schema"]) is not int or report["schema"] != 1:
        raise Refused("unsupported runtime report")
    for role in ("parent", "child"):
        checks = report[role]
        if not isinstance(checks, dict) or set(checks) != CHECKS:
            raise Refused("incomplete runtime checks")
        for key in sorted(CHECKS):
            if checks[key] is not True:
                raise Refused(f"runtime check failed: {role}.{key}")


def parse_report(text: str) -> dict[str, Any]:
    def unique_object(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise Refused("duplicate runtime report field")
            result[key] = value
        return result
    try:
        if len(text) > 16384:
            raise Refused("oversized runtime report")
        report = json.loads(text, object_pairs_hook=unique_object)
    except (ValueError, TypeError, RecursionError):
        raise Refused("invalid runtime report") from None
    validate_report(report)
    return report


def run_probe(env: Mapping[str, str]) -> dict[str, object]:
    require_context(env)  # Before temporary files, sockets, image pulls or Docker access.
    if not re.fullmatch(r"[0-9a-f]{40}", env.get("GITHUB_SHA", "")) or not re.fullmatch(
        r"[1-9][0-9]*", env.get("GITHUB_RUN_ID", ""),
    ):
        raise Refused("missing execution identity")
    if not re.fullmatch(r"[1-9][0-9]*", env.get("GITHUB_RUN_ATTEMPT", "")):
        raise Refused("missing execution attempt")
    payload = Path(__file__).with_name("payload.py")
    if payload.is_symlink() or not payload.is_file():
        raise Refused("invalid probe source")
    payload = payload.resolve(strict=True)
    payload_digest = hashlib.sha256(payload.read_bytes()).hexdigest()
    name = "e2-admission-" + uuid.uuid4().hex
    with tempfile.TemporaryDirectory(prefix="e2-admission-", dir=env["RUNNER_TEMP"]) as scratch:
        home = Path(scratch)
        (home / "docker").mkdir()
        docker_env = {"PATH": "/usr/bin:/bin", "HOME": str(home), "LANG": "C.UTF-8", "DOCKER_CONFIG": str(home / "docker")}

        def docker(arguments: list[str], timeout: int = 30) -> str:
            result = subprocess.run(
                ["/usr/bin/docker", *arguments], env=docker_env, capture_output=True,
                text=True, timeout=timeout, check=False,
            )
            if result.returncode:
                raise Refused("Docker operation refused; no retry or alternative profile")
            return result.stdout

        # Only the trusted Docker client fetches the reviewed, pinned runtime.
        # No installer, registry login, package install or image-provided script.
        docker(["pull", "--platform=linux/amd64", IMAGE], timeout=180)
        canary = home / "host-canary"
        canary.write_text(uuid.uuid4().hex)
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            listener.listen(1)  # A live host-loopback positive control, never passed as an FD.
            host_env = {
                "E2_HOST_CANARY": str(canary), "E2_HOST_PORT": str(listener.getsockname()[1]),
                **{f"E2_HOST_{key.upper()}_NS": os.readlink(f"/proc/self/ns/{key}") for key in ("net", "mnt", "pid")},
            }
            created = False
            try:
                docker(container_command(name, payload, host_env))
                created = True
                inspection = json.loads(docker(["container", "inspect", name]))
                if not isinstance(inspection, list) or len(inspection) != 1:
                    raise Refused("invalid Docker inspection")
                validate_container(inspection[0], payload)  # Inspect before starting any image process.
                report = parse_report(docker(["start", "--attach", name], timeout=45))
                state = json.loads(docker(["container", "inspect", name]))[0]["State"]
                if state.get("Running") is not False or state.get("ExitCode") != 0 or state.get("OOMKilled") is not False:
                    raise Refused("container did not exit cleanly")
                if hashlib.sha256(payload.read_bytes()).hexdigest() != payload_digest:
                    raise Refused("read-only probe source changed")
            finally:
                if created:
                    docker(["container", "rm", "--force", name])
                    # Read back the exact name; an empty list is the deletion receipt.
                    if docker(["container", "ls", "--all", "--filter", f"name=^/{name}$", "--format", "{{.Names}}"]).strip():
                        raise Refused("container cleanup not verified")
    return {
        "schema": 1, "status": "PASS", "claim": "synthetic runner smoke check only",
        "task_id": "S00.12-E2-runner-admission", "profile_id": "e2-github-admission-v1",
        "run_id": env["GITHUB_RUN_ID"], "attempt": env["GITHUB_RUN_ATTEMPT"], "revision": env["GITHUB_SHA"],
        "image": IMAGE, "probe_sha256": payload_digest,
        "checks": report, "pi_executed": False, "provider_calls": 0,
        "e2_complete": False, "reference_host_admitted": False,
    }


def main() -> int:
    try:
        if sys.argv[1:] != ["--run"]:
            raise Refused("expected --run")
        print(json.dumps(run_probe(os.environ), sort_keys=True))
        return 0
    except Refused as error:
        print(json.dumps({"schema": 1, "status": "REFUSED", "reason": str(error)}))
        return 1
    except (OSError, ValueError, KeyError, TypeError, IndexError, subprocess.SubprocessError):
        print(json.dumps({"schema": 1, "status": "REFUSED", "reason": "runner operation failed; no fallback"}))
        return 1


if __name__ == "__main__":
    sys.exit(main())
