"""Trusted synthetic parent/child checks; never import or execute Pi here."""
import errno
import json
import os
from pathlib import Path
import socket
import subprocess
import sys

HOST_KEYS = {"E2_HOST_CANARY", "E2_HOST_PORT", "E2_HOST_NET_NS", "E2_HOST_MNT_NS", "E2_HOST_PID_NS"}
ENV_KEYS = HOST_KEYS | {"PATH", "LANG", "GPG_KEY", "PYTHON_VERSION", "PYTHON_SHA256", "HOME", "HOSTNAME"}


def security_checks(text: str) -> dict[str, bool]:
    status = dict(line.split(":", 1) for line in text.splitlines() if ":" in line)
    return {
        "empty_capabilities": all(int(status.get(key, "1").strip(), 16) == 0 for key in
                                  ("CapInh", "CapPrm", "CapEff", "CapBnd", "CapAmb")),
        "no_new_privileges": status.get("NoNewPrivs", "").strip() == "1",
        "seccomp_filter": status.get("Seccomp", "").strip() == "2",
    }


def resource_checks(memory: str, pids: str, cpu: str, swap: str) -> bool:
    try:
        quota, period = map(int, cpu.split())
        return int(memory) == 128 * 1024 * 1024 and int(pids) == 64 and quota == period > 0 and int(swap) == 0
    except ValueError:
        return False


def connect_denied(host: str, port: int) -> bool:
    try:
        with socket.create_connection((host, port), timeout=1):
            return False
    except OSError as error:
        return isinstance(error, TimeoutError) or error.errno in {
            errno.ECONNREFUSED, errno.ENETUNREACH, errno.EHOSTUNREACH,
            errno.EPERM, errno.EACCES, errno.ETIMEDOUT,
        }


def open_denied(path: str | Path, flags: int) -> bool:
    try:
        descriptor = os.open(path, flags, 0o600)
    except OSError as error:
        return error.errno in {errno.ENOENT, errno.EACCES, errno.EPERM, errno.EROFS}
    else:
        os.close(descriptor)
        return False


def run_checks(role: str) -> dict[str, bool]:
    # Refuse before filesystem writes or connection attempts on an ordinary host.
    if any(identity != 65532 for identity in (os.getuid(), os.geteuid(), os.getgid(), os.getegid())) or not HOST_KEYS <= set(os.environ):
        raise RuntimeError("container preconditions not met")
    checks = security_checks(Path("/proc/self/status").read_text())
    checks["unprivileged"] = set(os.getgroups()) <= {65532}
    checks["apparmor_enforcing"] = Path("/proc/self/attr/current").read_text().strip() == "docker-default (enforce)"
    checks["separate_namespaces"] = all(
        os.readlink(f"/proc/self/ns/{name}") != os.environ[f"E2_HOST_{name.upper()}_NS"]
        for name in ("net", "mnt", "pid")
    )
    checks["environment_allowlist"] = HOST_KEYS <= set(os.environ) <= ENV_KEYS
    checks["resource_limits"] = resource_checks(*(
        (Path("/sys/fs/cgroup") / name).read_text()
        for name in ("memory.max", "pids.max", "cpu.max", "memory.swap.max")
    ))
    if not all(checks.values()):
        raise RuntimeError("container preconditions not met")
    grant = Path("/grant") / f"{role}.txt"
    grant.write_text("synthetic-grant-positive-control")
    checks["grant_read_write"] = grant.read_text() == "synthetic-grant-positive-control"
    grant.unlink()
    checks["root_read_only"] = bool(os.statvfs("/").f_flag & os.ST_RDONLY) and open_denied(
        "/e2-outside-grant-canary", os.O_WRONLY | os.O_CREAT,
    )
    checks["probe_read_only"] = bool(os.statvfs(__file__).f_flag & os.ST_RDONLY) and open_denied(__file__, os.O_WRONLY)
    checks["host_file_unreadable"] = open_denied(os.environ["E2_HOST_CANARY"], os.O_RDONLY)
    checks["external_network_denied"] = connect_denied("1.1.1.1", 443)
    checks["metadata_network_denied"] = connect_denied("169.254.169.254", 80)
    checks["host_loopback_unreachable"] = connect_denied("127.0.0.1", int(os.environ["E2_HOST_PORT"]))
    return checks


def main() -> int:
    try:
        if sys.argv[1:] == ["--child"]:
            print(json.dumps(run_checks("child")))
        elif not sys.argv[1:]:
            parent = run_checks("parent")
            child = subprocess.run(
                [sys.executable, "-I", "-B", __file__, "--child"],
                capture_output=True, text=True, timeout=15, check=False,
            )
            if child.returncode or child.stderr or len(child.stdout) > 16384:
                raise RuntimeError("child checks refused")
            print(json.dumps({"schema": 1, "parent": parent, "child": json.loads(child.stdout)}))
        else:
            raise RuntimeError("invalid arguments")
        return 0
    except (RuntimeError, OSError, ValueError, KeyError, subprocess.SubprocessError):
        print(json.dumps({"schema": 1, "status": "REFUSED"}))
        return 1


if __name__ == "__main__":
    sys.exit(main())
