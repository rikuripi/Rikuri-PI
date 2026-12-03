"""Fixed future Pi profile; pure constructors/validation never invoke Docker."""
from pathlib import Path
from typing import Any

IMAGE = "docker.io/library/python@sha256:1475c4f5b6bcb7d35e57661d6f5d7429ec4041275633c15f2b49350ac898276d"
IMAGE_CONFIG_ID = "sha256:f4a31709c79ea38eafccf1234211e87d36625b5f9752d3df28319b43b48c0f23"
PROFILE_ID = "e2-pi-standalone-v1"
HOST_KEYS = frozenset({"E2_HOST_CANARY", "E2_HOST_PORT", "E2_HOST_NET_NS", "E2_HOST_MNT_NS", "E2_HOST_PID_NS"})
TMPFS = {
    "/grant": "rw,noexec,nosuid,nodev,size=8m,mode=0700,uid=65532,gid=65532",
    "/tmp": "rw,noexec,nosuid,nodev,size=32m,mode=1777",
}
FILES = ("worker.py", "probe.py", "rpc.py", "extension.mjs", "wire-client.mjs")
ENV_KEYS = HOST_KEYS | {"E2_TASK_ID", "E2_RUN_ID", "PATH", "LANG", "HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME",
                       "GPG_KEY", "PYTHON_VERSION", "PYTHON_SHA256", "HOSTNAME"}


def mount_sources(release: Path, endpoint: Path, source: Path) -> dict[str, Path]:
    return {"/pi": release, "/model.sock": endpoint,
            **{f"/probe/{name}": source / name for name in FILES}}


def worker_env(host_env: dict[str, str]) -> dict[str, str]:
    if set(host_env) != HOST_KEYS | {"E2_TASK_ID", "E2_RUN_ID"}:
        raise ValueError("worker environment shape refused")
    return {**host_env, "HOME": "/grant/home", "XDG_CONFIG_HOME": "/grant/config",
            "XDG_CACHE_HOME": "/grant/cache", "LANG": "C.UTF-8", "PATH": "/usr/local/bin:/usr/bin:/bin"}


def container_command(name: str, sources: dict[str, Path], host_env: dict[str, str]) -> list[str]:
    if set(sources) != {"/pi", "/model.sock", *[f"/probe/{n}" for n in FILES]}:
        raise ValueError("mount shape refused")
    if any(not p.is_absolute() or "," in str(p) for p in sources.values()):
        raise ValueError("mount path refused")
    command = ["create", "--interactive", "--name", name, "--platform=linux/amd64", "--pull=never",
               "--network=none", "--read-only", "--user=65532:65532", "--cap-drop=ALL",
               "--security-opt=no-new-privileges=true", "--security-opt=apparmor=docker-default",
               "--ipc=none", "--cgroupns=private", "--pids-limit=64", "--memory=512m", "--memory-swap=512m",
               "--cpus=1", "--ulimit=nofile=128:128", "--workdir=/grant", "--log-driver=none"]
    for destination, source in sources.items():
        command.extend(["--mount", f"type=bind,src={source},dst={destination},readonly"])
    for destination, options in TMPFS.items():
        command.extend(["--tmpfs", f"{destination}:{options}"])
    command.extend(f"--env={key}={value}" for key, value in sorted(worker_env(host_env).items()))
    return command + [IMAGE, "python3", "-I", "-B", "/probe/worker.py"]


def validate_container(data: dict[str, Any], sources: dict[str, Path], host_env: dict[str, str]) -> None:
    expected = {"NetworkMode": "none", "ReadonlyRootfs": True, "Privileged": False,
                "CapDrop": ["ALL"], "CapAdd": None, "PidsLimit": 64,
                "Memory": 536870912, "MemorySwap": 536870912, "NanoCpus": 1000000000,
                "PidMode": "", "IpcMode": "none", "UTSMode": "", "UsernsMode": "", "CgroupnsMode": "private",
                "Devices": [], "DeviceRequests": None, "Binds": None, "VolumesFrom": None, "GroupAdd": None,
                "Tmpfs": TMPFS, "LogConfig": {"Type": "none", "Config": {}},
                "Ulimits": [{"Name": "nofile", "Soft": 128, "Hard": 128}]}
    try:
        host, config, mounts = data["HostConfig"], data["Config"], data["Mounts"]
        valid = data["Image"] == IMAGE_CONFIG_ID and config["Image"] == IMAGE and config["User"] == "65532:65532"
        valid = valid and not config.get("Entrypoint") and config["Cmd"] == ["python3", "-I", "-B", "/probe/worker.py"]
        valid = valid and all(type(host.get(k)) is type(v) and host.get(k) == v for k, v in expected.items())
        valid = valid and set(host["SecurityOpt"]) in (
            {"no-new-privileges=true", "apparmor=docker-default"}, {"no-new-privileges", "apparmor=docker-default"})
        entries = config["Env"]
        environment = dict(item.split("=", 1) for item in entries)
        valid = valid and len(environment) == len(entries)
        required = ENV_KEYS - {"HOSTNAME"}
        valid = valid and required <= set(environment) <= ENV_KEYS
        valid = valid and all(environment.get(k) == v for k, v in worker_env(host_env).items())
        valid = valid and len(mounts) == len(sources) and {m["Destination"] for m in mounts} == set(sources)
        valid = valid and all(m.get("Type") == "bind" and m.get("RW") is False
                              and m.get("Source") == str(sources[m["Destination"]])
                              and m.get("Propagation") == "rprivate" for m in mounts)
    except (KeyError, TypeError, ValueError, AttributeError):
        valid = False
    if not valid:
        raise ValueError("exact Pi container profile mismatch; not started")
