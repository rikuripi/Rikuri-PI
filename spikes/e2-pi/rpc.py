"""Bounded JSON-lines subprocess transport; fixture tests are not Pi evidence."""
import json
import os
import selectors
import signal
import subprocess
import time
from typing import Any, Callable


def decode(text: str) -> dict[str, Any]:
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError("duplicate wire field")
            result[key] = value
        return result
    def invalid_constant(value):
        raise ValueError("non-finite wire value")
    if len(text) > 65536:
        raise ValueError("wire line budget exceeded")
    value = json.loads(text, object_pairs_hook=unique, parse_constant=invalid_constant)
    if not isinstance(value, dict):
        raise ValueError("wire object required")
    return value


class JsonProcess:
    def __init__(self, command: list[str], env: dict[str, str]):
        self.process = subprocess.Popen(command, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=subprocess.PIPE, start_new_session=True, close_fds=True)
        self.selector = selectors.DefaultSelector()
        for stream, role in ((self.process.stdout, "stdout"), (self.process.stderr, "stderr")):
            if stream is None:
                raise RuntimeError("missing child pipe")
            os.set_blocking(stream.fileno(), False)
            self.selector.register(stream, selectors.EVENT_READ, role)
        self.buffer = b""
        self.records: list[dict[str, Any]] = []
        self.total_bytes = 0
        self.stderr_bytes = 0
        self.sequence = 0

    def send(self, value: dict[str, Any]) -> None:
        if self.process.stdin is None:
            raise RuntimeError("missing child input")
        data = json.dumps(value, allow_nan=False).encode() + b"\n"
        if len(data) > 4096:
            raise ValueError("command budget exceeded")
        self.process.stdin.write(data)
        self.process.stdin.flush()

    def wait_for(self, predicate: Callable[[dict[str, Any]], bool], start: int = 0, timeout: float = 20) -> dict[str, Any]:
        deadline = time.monotonic() + timeout
        scanned = start
        while True:
            for record in self.records[scanned:]:
                if predicate(record):
                    return record
            scanned = len(self.records)
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                raise TimeoutError("wire deadline exceeded")
            ready = self.selector.select(remaining)
            if not ready:
                raise TimeoutError("wire deadline exceeded")
            for key, _ in ready:
                chunk = os.read(key.fd, 8192)
                if not chunk:
                    self.selector.unregister(key.fileobj)
                    if key.data == "stdout":
                        if self.buffer:
                            raise ValueError("truncated wire record")
                        if not any(predicate(r) for r in self.records[start:]):
                            raise ValueError("child exited before required record")
                    continue
                if key.data == "stderr":
                    self.stderr_bytes += len(chunk)
                    if self.stderr_bytes > 16384:
                        raise ValueError("child diagnostics budget exceeded")
                    continue
                self.total_bytes += len(chunk)
                if self.total_bytes > 1048576:
                    raise ValueError("wire output budget exceeded")
                self.buffer += chunk
                while b"\n" in self.buffer:
                    line, self.buffer = self.buffer.split(b"\n", 1)
                    if len(self.records) >= 512:
                        raise ValueError("wire record budget exceeded")
                    self.records.append(decode(line.decode("utf-8")))
                if len(self.buffer) > 65536:
                    raise ValueError("wire line budget exceeded")

    def request(self, command: str, fields: dict[str, Any], timeout: float = 20) -> dict[str, Any]:
        start = len(self.records)
        self.sequence += 1
        identity = f"e2-{self.sequence}"
        self.send({**fields, "type": command, "id": identity})
        response = self.wait_for(lambda r: r.get("type") == "response" and r.get("id") == identity, start, timeout)
        if response.get("success") is not True or response.get("command") != command:
            raise ValueError("RPC command refused")
        return response

    def close(self) -> bool:
        clean = True
        if self.process.stdin and not self.process.stdin.closed:
            try:
                self.process.stdin.close()
            except BrokenPipeError:
                pass
        try:
            self.process.wait(timeout=5)
        except subprocess.TimeoutExpired:
            clean = False
            os.killpg(self.process.pid, signal.SIGTERM)
            try:
                self.process.wait(timeout=2)
            except subprocess.TimeoutExpired:
                os.killpg(self.process.pid, signal.SIGKILL)
                self.process.wait(timeout=2)
        finally:
            self.selector.close()
            for stream in (self.process.stdout, self.process.stderr):
                if stream:
                    stream.close()
        return clean and self.process.returncode == 0
