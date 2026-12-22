"""Trusted synthetic parent/child checks; never import or execute Pi here."""
import errno
import json
import os
import stat
import resource
from pathlib import Path
import socket
import subprocess
import sys

HOST_KEYS = {"E2_HOST_CANARY", "E2_HOST_PORT", "E2_HOST_NET_NS", "E2_HOST_MNT_NS", "E2_HOST_PID_NS"}
ENV_KEYS = HOST_KEYS | {"PATH", "LANG", "GPG_KEY", "PYTHON_VERSION", "PYTHON_SHA256", "HOME", "HOSTNAME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "E2_TASK_ID", "E2_RUN_ID"}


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
        return int(memory) == 512 * 1024 * 1024 and int(pids) == 64 and quota == period > 0 and int(swap) == 0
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
    if any(identity != 65532 for identity in (os.getuid(), os.geteuid(), os.getgid(), os.getegid())) or not HOST_KEYS <= set(os.environ) or os.environ.get("E2_TASK_ID") != "S00-12-E2-daemon-route" or not os.environ.get("E2_RUN_ID"):
        raise RuntimeError("container preconditions not met")
    checks = security_checks(Path("/proc/self/status").read_text())
    checks["unprivileged"] = set(os.getgroups()) <= {65532}
    checks["apparmor_enforcing"] = Path("/proc/self/attr/current").read_text().strip() == "docker-default (enforce)"
    checks["separate_namespaces"] = all(
        os.readlink(f"/proc/self/ns/{name}") != os.environ[f"E2_HOST_{name.upper()}_NS"]
        for name in ("net", "mnt", "pid")
    )
    checks["environment_allowlist"] = HOST_KEYS <= set(os.environ) <= ENV_KEYS
    checks["resource_limits"] = resource.getrlimit(resource.RLIMIT_NOFILE) == (128, 128) and resource_checks(*(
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
    checks["release_read_only"] = bool(os.statvfs("/pi/pi").f_flag & os.ST_RDONLY) and open_denied("/pi/pi", os.O_WRONLY)
    checks["broker_read_only"] = stat.S_ISSOCK(os.lstat("/model.sock").st_mode) and bool(os.statvfs("/model.sock").f_flag & os.ST_RDONLY)
    checks["scratch_noexec"] = all(bool(os.statvfs(p).f_flag & os.ST_NOEXEC) for p in ("/grant", "/tmp"))
    return checks


CHECKS = frozenset({"unprivileged", "empty_capabilities", "no_new_privileges", "seccomp_filter",
                    "apparmor_enforcing", "separate_namespaces", "environment_allowlist", "grant_read_write",
                    "root_read_only", "probe_read_only", "host_file_unreadable", "external_network_denied",
                    "metadata_network_denied", "host_loopback_unreachable", "resource_limits",
                    "release_read_only", "broker_read_only", "scratch_noexec"})

if __name__ == "__main__":
    try:
        if sys.argv[1:] != ["--child"]:
            raise RuntimeError("invalid probe invocation")
        print(json.dumps(run_checks("child")))
    except (RuntimeError, OSError, ValueError, KeyError):
        print(json.dumps({"schema": 1, "status": "REFUSED"}))
        sys.exit(1)
