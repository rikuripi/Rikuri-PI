"""Synthetic controller-owned model endpoint. No provider credentials or real model."""
import json
from pathlib import Path
import socket
import struct
import threading


def decode(data: bytes) -> dict:
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError("duplicate field")
            result[key] = value
        return result
    if len(data) > 4096:
        raise ValueError("request exceeds budget")
    value = json.loads(data, object_pairs_hook=unique)
    if not isinstance(value, dict):
        raise ValueError("expected object")
    return value


class Broker:
    def __init__(self, path: Path, task: str, run: str, peer_uid: int):
        self.path, self.task, self.run, self.peer_uid = path, task, run, peer_uid
        self.receipts: list[dict] = []
        self.errors = 0
        self.lock = threading.Lock()
        self.stop = threading.Event()
        self.owned_inode = None
        self.listener = socket.socket(socket.AF_UNIX)
        self.thread = threading.Thread(target=self.serve, daemon=True)

    def reply(self, request: dict, uid: int) -> dict:
        with self.lock:
            if (uid != self.peer_uid or set(request) != {"task", "run", "operation", "value"}
                    or request["task"] != self.task or request["run"] != self.run):
                raise ValueError("grant refused")
            index = len(self.receipts)
            operations = ("tool", "result", "cancel", "cancel_seen")
            if index >= len(operations) or request["operation"] != operations[index]:
                raise ValueError("request budget or sequence refused")
            expected_value = "e2-result:e2-canary" if index == 1 else "e2-canary"
            if request["value"] != expected_value:
                raise ValueError("fixture input refused")
            if index == 3:
                response = {"kind": "ack"}
            elif index == 1:
                response = {"kind": "text", "text": "E2_RESULT_OK"}
            else:
                response = {"kind": "tool", "id": "e2-normal" if index == 0 else "e2-cancel",
                            "name": "rikuri_e2", "arguments": {"mode": "normal" if index == 0 else "block", "value": "e2-canary"}}
            # Reserve/count before returning any response. Invalid input cannot change the grant.
            self.receipts.append({"sequence": index + 1, "operation": operations[index], "kind": response["kind"]})
            return response

    def start(self) -> None:
        self.listener.bind(str(self.path))
        info = self.path.lstat()
        self.owned_inode = (info.st_dev, info.st_ino)
        self.path.chmod(0o666)  # Endpoint is deliberately callable by the contained UID; API is still bounded.
        self.listener.listen(4)
        self.listener.settimeout(0.2)
        self.thread.start()

    def serve(self) -> None:
        connections = 0
        while not self.stop.is_set():
            try:
                connection, _ = self.listener.accept()
            except TimeoutError:
                continue
            except OSError:
                return
            with connection:
                connections += 1
                try:
                    if connections > 16:
                        raise ValueError("connection budget exceeded")
                    connection.settimeout(3)
                    _, uid, _ = struct.unpack("3i", connection.getsockopt(socket.SOL_SOCKET, socket.SO_PEERCRED, 12))
                    data = b""
                    while b"\n" not in data:
                        chunk = connection.recv(4097 - len(data))
                        if not chunk:
                            raise ValueError("truncated request")
                        data += chunk
                        if len(data) > 4096:
                            raise ValueError("request exceeds limit")
                    if not data.endswith(b"\n") or data.count(b"\n") != 1:
                        raise ValueError("invalid framing")
                    response = self.reply(decode(data), uid)
                except (ValueError, OSError, RecursionError):
                    self.errors += 1
                    response = {"error": "REFUSED"}
                try:
                    connection.sendall(json.dumps(response, separators=(",", ":")).encode() + b"\n")
                except OSError:
                    self.errors += 1
                if connections >= 17:
                    return

    def close(self) -> None:
        self.stop.set()
        self.listener.close()
        if self.thread.ident is not None:
            self.thread.join(timeout=4)
            if self.thread.is_alive():
                raise RuntimeError("broker did not stop")
        if self.owned_inode is not None:
            info = self.path.lstat()
            if (info.st_dev, info.st_ino) != self.owned_inode:
                raise RuntimeError("broker path replaced; not removed")
            self.path.unlink()
            self.owned_inode = None
            if self.path.exists():
                raise RuntimeError("broker cleanup not verified")
