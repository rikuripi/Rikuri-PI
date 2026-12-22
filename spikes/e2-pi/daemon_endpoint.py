"""Host side of the Pi -> rikurid-e2-fixture model route. Experiment only.

Stages the feature-built fixture as a root-owned copy, gives it an owner-only
socket directory owned by UID/GID 65532 (Pi's UID inside the container) and
runs it as that UID. The 0600 socket lets only 65532 and root connect, so the
kernel does the peer check. The fixture runs outside the container's
namespaces; Pi only sees the read-only bind-mounted socket. Sharing the UID
number is a limit of this fixture, not the production endpoint design.
"""
import hashlib
import json
import os
from pathlib import Path
import re
import select
import subprocess
import time
import uuid

PI_UID = 65532
OPERATIONS = ["tool", "result", "cancel", "cancel_seen"]
READY = {"schema": 1, "status": "READY", "mode": "e2-fixture", "kernel_opened": False, "provider_calls": 0}
COMPLETE = {"schema": 1, "status": "COMPLETE", "mode": "e2-fixture", "model_responses": 3,
            "cancellation_acks": 1, "requests_refused": 0, "kernel_opened": False,
            "provider_calls": 0, "cleanup_verified": True}
LIFETIME = 45  # The fixture's own fixed serving lifetime, seconds after READY.
ID = re.compile(r"[A-Za-z0-9_-]{1,64}")
SETPRIV = "/usr/bin/setpriv"
# Root-owned, on the root filesystem. Not /run: Ubuntu mounts it noexec, and run 50964638864
# failed there with "setpriv: failed to execute ...: Permission denied".
STAGE_PARENT = Path("/var/lib/rikuri-e2-pi")


class Refused(RuntimeError):
    pass


def root_prefix() -> list[str]:
    """Run as root: directly when already root, else passwordless sudo (hosted runner)."""
    return [] if os.geteuid() == 0 else ["/usr/bin/sudo", "-n"]


def as_root(args: list[str], timeout: int = 10) -> None:
    result = subprocess.run([*root_prefix(), *args], capture_output=True, text=True,
                            timeout=timeout, check=False, env={"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"})
    if result.returncode:
        raise Refused("privileged staging step refused; no fallback")


def exact(value: dict | None, expected: dict) -> bool:
    """Same keys and values with the same JSON types: 0 is not false, 1 is not true."""
    return (isinstance(value, dict) and set(value) == set(expected)
            and all(type(value[k]) is type(v) and value[k] == v for k, v in expected.items()))


def decode_line(line: bytes) -> dict:
    if len(line) > 4096 or not line.endswith(b"\n"):
        raise Refused("invalid fixture report framing")
    value = json.loads(line)
    if not isinstance(value, dict):
        raise Refused("invalid fixture report")
    return value


class DaemonEndpoint:
    """Same surface as broker.Broker: path, start(), close(), receipts, errors."""

    def __init__(self, binary: Path, task: str, run: str, stage_parent: Path = STAGE_PARENT,
                 lifetime: float = LIFETIME, grace: float = 5):
        if not ID.fullmatch(task) or not ID.fullmatch(run):
            raise Refused("identity the fixture would refuse")
        if not binary.is_absolute() or binary.is_symlink() or not binary.is_file():
            raise Refused("invalid fixture binary")
        self.binary, self.task, self.run = binary, task, run
        self.stage_parent = stage_parent
        self.stage = stage_parent / f"e2pi-{uuid.uuid4().hex}"
        self.path = self.stage / "sock" / "model.sock"
        self.receipts: list[dict] = []
        self.errors = 0
        self.report: dict | None = None
        self.process: subprocess.Popen | None = None
        self.ready_at: float | None = None
        self.staged = False
        self.lifetime, self.grace = lifetime, grace
        self.stderr_tail = ""

    def start(self) -> None:
        if not self.stage_parent.is_absolute():
            raise Refused("staging location must be absolute")
        if not self.stage_parent.exists():
            as_root(["/usr/bin/install", "-d", "-o", "0", "-g", "0", "-m", "0755", str(self.stage_parent)])
        parent = self.stage_parent.lstat()
        if self.stage_parent.is_symlink() or not self.stage_parent.is_dir() or parent.st_mode & 0o022:
            raise Refused("staging location must be a real directory writable only by its owner")
        if os.statvfs(self.stage_parent).f_flag & os.ST_NOEXEC:
            raise Refused("staging location is mounted noexec; the fixture could not be executed there")
        try:
            as_root(["/usr/bin/install", "-d", "-o", "0", "-g", "0", "-m", "0755", str(self.stage)])
            self.staged = True
            as_root(["/usr/bin/install", "-o", "0", "-g", "0", "-m", "0555", str(self.binary),
                     str(self.stage / "rikurid-e2-fixture")])
            if fixture_sha256(self.stage / "rikurid-e2-fixture") != fixture_sha256(self.binary):
                raise Refused("staged fixture differs from the built binary")
            as_root(["/usr/bin/install", "-d", "-o", str(PI_UID), "-g", str(PI_UID), "-m", "0700",
                     str(self.path.parent)])
            self.process = subprocess.Popen(
                [*root_prefix(), SETPRIV, f"--reuid={PI_UID}", f"--regid={PI_UID}", "--clear-groups",
                 "--no-new-privs", "--", str(self.stage / "rikurid-e2-fixture"), "--e2-fixture",
                 "--socket", str(self.path), "--task-id", self.task, "--run-id", self.run],
                stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                env={"PATH": "/usr/bin:/bin", "LANG": "C.UTF-8"})
            ready, _, _ = select.select([self.process.stdout], [], [], 10)
            line = self.process.stdout.readline(4097) if ready else b""
            if not line or not exact(decode_line(line), READY):
                raise Refused("fixture endpoint did not report READY")
            self.ready_at = time.monotonic()
        except (Refused, OSError, ValueError, subprocess.SubprocessError):
            self.close_quietly()
            raise Refused("fixture endpoint start refused; no fallback")

    def close(self) -> None:
        """Wait for the fixture to finish its grant, require COMPLETE, verify cleanup."""
        try:
            if self.process is None:
                raise Refused("fixture endpoint never started")
            remaining = self.lifetime + self.grace - (time.monotonic() - (self.ready_at or time.monotonic()))
            try:
                self.process.wait(timeout=max(remaining, 1))
            except subprocess.TimeoutExpired:
                self.stop()
                raise Refused("fixture endpoint outlived its fixed lifetime")
            # Read through the same buffered reader start() used, so nothing it buffered is lost.
            output = self.process.stdout.read(8193)
            self.process.stdout.close()
            self.read_stderr()
            lines = output.splitlines(keepends=True)
            report = decode_line(lines[0]) if len(lines) == 1 and len(output) <= 8192 else None
            self.report = report
            if self.process.returncode != 0 or not exact(report, COMPLETE):
                self.errors += 1
                raise Refused("fixture grant incomplete or a request was refused")
            self.receipts = [{"sequence": i + 1, "operation": op, "source": "rikurid-e2-fixture"}
                             for i, op in enumerate(OPERATIONS)]
        finally:
            self.unstage()

    def read_stderr(self) -> None:
        """Keep at most 2 KiB of the exited fixture's own diagnostics (first-party text)."""
        if self.process is not None and self.process.stderr is not None and not self.process.stderr.closed:
            self.stderr_tail = self.process.stderr.read(2048).decode("utf-8", "replace")
            self.process.stderr.close()

    def abort(self) -> None:
        """On a failure elsewhere: stop the fixture now, remove its socket and the staged files."""
        if self.process is not None and self.process.poll() is None:
            try:
                self.stop()
            except Refused:
                pass  # It may have exited between poll and kill; unstage below verifies.
        try:
            if self.process is not None:
                if self.process.poll() is not None:
                    self.read_stderr()
                if self.process.stdout is not None:
                    self.process.stdout.close()
            if self.staged and self.process is not None and self.process.poll() is not None:
                # Only the exact socket name the fixture bound; rmdir still refuses anything else.
                as_root(["/usr/bin/rm", "-f", "--", str(self.path)])
        finally:
            self.unstage()

    def stop(self) -> None:
        """Kill an overrunning fixture: the staged copy runs as Pi's UID, possibly under sudo."""
        as_root(["/usr/bin/pkill", "-KILL", "-f", "--", re.escape(f"{self.stage}/rikurid-e2-fixture --e2-fixture ")])
        try:
            self.process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            pass

    def close_quietly(self) -> None:
        try:
            if self.process is not None and self.process.poll() is None:
                try:
                    self.process.wait(timeout=self.lifetime + self.grace)
                except subprocess.TimeoutExpired:
                    self.stop()
        finally:
            if self.process is not None and self.process.stdout is not None:
                self.process.stdout.close()
            if self.process is not None and self.process.poll() is not None:
                self.read_stderr()
            try:
                self.unstage()
            except Refused:
                pass

    def unstage(self) -> None:
        """Remove only what start() staged; rmdir fails if a socket was left behind."""
        if not self.staged:
            return
        if self.process is not None and self.process.poll() is None:
            raise Refused("fixture still running; staged files kept")
        as_root(["/usr/bin/rm", "-f", "--", str(self.stage / "rikurid-e2-fixture")])
        if self.path.parent.exists():
            as_root(["/usr/bin/rmdir", "--", str(self.path.parent)])
        as_root(["/usr/bin/rmdir", "--", str(self.stage)])
        self.staged = False
        if self.stage.exists():
            raise Refused("staged endpoint cleanup not verified")


def fixture_sha256(binary: Path) -> str:
    return hashlib.sha256(binary.read_bytes()).hexdigest()
