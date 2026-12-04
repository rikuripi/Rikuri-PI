"""Fixed experimental Rust profile; pure constructors never invoke Docker."""
from pathlib import Path
from protocol import IMAGE, IMAGE_CONFIG, MEMORY, PIDS

PROFILE = "e2-mutation-rust-v1"
MOUNTS = frozenset({"/probe", "/common", "/source", "/seed", "/tool", "/input"})
HOST_KEYS = frozenset({"E2_HOST_CANARY", "E2_HOST_PORT", "E2_HOST_NET_NS", "E2_HOST_MNT_NS", "E2_HOST_PID_NS", "MUTATION_TASK", "MUTATION_RUN_ID"})
RUST_BIN = "/usr/local/rustup/toolchains/1.98.1-x86_64-unknown-linux-gnu/bin"
TMPFS = {"/work": "rw,exec,nosuid,nodev,size=10g,mode=0700,uid=65532,gid=65532",
         "/tmp": "rw,noexec,nosuid,nodev,size=64m,mode=1777"}
ENV_KEYS = HOST_KEYS | {"PATH", "HOME", "LANG", "HOSTNAME", "RUSTUP_HOME", "CARGO_HOME", "RUST_VERSION"}
HOST_EXPECTED = {
    "NetworkMode": "none", "ReadonlyRootfs": True, "Privileged": False, "Init": False,
    "CapDrop": ["ALL"], "CapAdd": None, "PidsLimit": PIDS,
    "Memory": MEMORY, "MemorySwap": MEMORY, "NanoCpus": 4000000000,
    "PidMode": "", "IpcMode": "none", "UTSMode": "", "UsernsMode": "", "CgroupnsMode": "private",
    "Devices": [], "DeviceRequests": None, "Binds": None, "VolumesFrom": None, "GroupAdd": None,
    "Tmpfs": TMPFS, "LogConfig": {"Type": "none", "Config": {}},
    "Ulimits": [{"Name": "nofile", "Soft": 1024, "Hard": 1024}],
}


def worker_env(host_env):
    if set(host_env) != HOST_KEYS:
        raise ValueError("worker environment shape refused")
    return {**host_env, "HOME": "/work/home", "CARGO_HOME": "/work/cargo", "LANG": "C.UTF-8",
            "RUSTUP_HOME": "/usr/local/rustup", "RUST_VERSION": "1.98.1",
            "PATH": RUST_BIN + ":/tool:/usr/bin:/bin"}


def container_command(name, sources, host_env):
    if set(sources) != MOUNTS or any(not p.is_absolute() or ',' in str(p) for p in sources.values()):
        raise ValueError("mount shape refused")
    command = ["create", "--interactive", "--name", name, "--platform=linux/amd64", "--pull=never",
               "--network=none", "--read-only", "--init=false", "--user=65532:65532", "--cap-drop=ALL",
               "--security-opt=no-new-privileges=true", "--security-opt=apparmor=docker-default",
               "--ipc=none", "--cgroupns=private", "--pids-limit=512", "--memory=12g", "--memory-swap=12g",
               "--cpus=4", "--ulimit=nofile=1024:1024", "--workdir=/work", "--log-driver=none"]
    for destination, source in sorted(sources.items()):
        command += ["--mount", f"type=bind,src={source},dst={destination},readonly"]
    for destination, options in TMPFS.items():
        command += ["--tmpfs", f"{destination}:{options}"]
    command += [f"--env={k}={v}" for k, v in sorted(worker_env(host_env).items())]
    return command + [IMAGE, "/usr/bin/python3", "-I", "-B", "/probe/worker.py"]


def validate_container(data, sources, host_env):
    try:
        host, config, mounts = data["HostConfig"], data["Config"], data["Mounts"]
        valid = data["Image"] == IMAGE_CONFIG and config["Image"] == IMAGE and config["User"] == "65532:65532"
        valid = valid and not config.get("Entrypoint") and config["Cmd"] == ["/usr/bin/python3", "-I", "-B", "/probe/worker.py"]
        valid = valid and config["WorkingDir"] == "/work" and set(sources) == MOUNTS
        valid = valid and all(type(host.get(k)) is type(v) and host[k] == v for k, v in HOST_EXPECTED.items())
        valid = valid and set(host["SecurityOpt"]) in (
            {"no-new-privileges=true", "apparmor=docker-default"}, {"no-new-privileges", "apparmor=docker-default"})
        entries = config["Env"]
        env = dict(item.split("=", 1) for item in entries)
        valid = valid and len(env) == len(entries) and ENV_KEYS - {"HOSTNAME"} <= set(env) <= ENV_KEYS
        valid = valid and all(env.get(k) == v for k, v in worker_env(host_env).items())
        valid = valid and len(mounts) == len(sources) and {m["Destination"] for m in mounts} == MOUNTS
        valid = valid and all(m.get("Type") == "bind" and m.get("RW") is False
                              and m.get("Source") == str(sources[m["Destination"]])
                              and m.get("Propagation") == "rprivate" for m in mounts)
    except (KeyError, TypeError, ValueError, AttributeError):
        valid = False
    if not valid:
        raise ValueError("exact mutation profile mismatch; not started")
