"""First-party worker: admit this profile, then drive actual Pi through bounded RPC."""
import json
import os
from pathlib import Path
import selectors
import subprocess
import sys
import time


def require(value: bool) -> None:
    if not value:
        raise ValueError("Pi trace did not satisfy the experiment contract")


def drive(wire) -> dict:
    try:
        state = wire.request("get_state", {})["data"]
        require(state.get("model", {}).get("provider") == "rikuri-fixture" and state["model"].get("id") == "fixture")
        wire.request("set_auto_compaction", {"enabled": False})
        wire.request("set_auto_retry", {"enabled": False})
        start = len(wire.records)
        wire.request("prompt", {"message": "E2_CANARY"})
        normal = wire.wait_for(lambda r: r.get("type") == "tool_execution_start" and r.get("toolCallId") == "e2-normal", start)
        require(normal.get("toolName") == "rikuri_e2" and normal.get("args") == {"mode": "normal", "value": "e2-canary"})
        ended = wire.wait_for(lambda r: r.get("type") == "tool_execution_end" and r.get("toolCallId") == "e2-normal", start)
        expected = [{"type": "text", "text": "e2-result:e2-canary"}]
        require(ended.get("isError") is False and ended.get("result", {}).get("content") == expected)
        wire.wait_for(lambda r: r.get("type") == "agent_end", start)
        messages = wire.request("get_messages", {})["data"]["messages"]
        require(isinstance(messages, list) and any(m.get("role") == "toolResult" and m.get("toolCallId") == "e2-normal"
                and m.get("toolName") == "rikuri_e2" and m.get("isError") is False and m.get("content") == expected for m in messages))
        require(any(m.get("role") == "assistant" and m.get("content") == [{"type":"text", "text":"E2_RESULT_OK"}] for m in messages))
        start = len(wire.records)
        wire.request("prompt", {"message": "E2_CANCEL"})
        blocked = wire.wait_for(lambda r: r.get("type") == "tool_execution_start" and r.get("toolCallId") == "e2-cancel", start)
        require(blocked.get("toolName") == "rikuri_e2" and blocked.get("args") == {"mode":"block", "value":"e2-canary"})
        wire.request("abort", {}, timeout=20)
        ended = wire.wait_for(lambda r: r.get("type") == "tool_execution_end" and r.get("toolCallId") == "e2-cancel", start)
        require(ended.get("isError") is True)
        wire.wait_for(lambda r: r.get("type") == "agent_end", start)
        state = wire.request("get_state", {})["data"]
        require(state.get("isStreaming") is False and state.get("isCompacting") is False
                and type(state.get("pendingMessageCount")) is int and state["pendingMessageCount"] == 0)
        require(wire.close())
        trace = []
        for record in wire.records:
            if record.get("type") in {"tool_execution_start", "tool_execution_end"}:
                keys = ("type", "toolCallId", "toolName", "isError")
                trace.append({k:record[k] for k in keys if k in record})
            elif record.get("type") == "response" and record.get("command") == "abort":
                trace.append({k:record[k] for k in ("type", "command", "success")})
        return {"schema":1, "kind":"pi_result", "tool_result_verified":True, "abort_acknowledged":True,
                "idle_after_abort":True, "pi_shutdown_clean":True, "rpc_records":len(wire.records), "trace":trace}
    finally:
        wire.close()


def execute_permission() -> dict:
    from rpc import decode
    selector = selectors.DefaultSelector()
    try:
        selector.register(sys.stdin, selectors.EVENT_READ)
        data = b""
        deadline = time.monotonic() + 15
        while b"\n" not in data:
            remaining = deadline - time.monotonic()
            if remaining <= 0 or not selector.select(remaining):
                raise ValueError("execution acknowledgement expired")
            chunk = os.read(sys.stdin.fileno(), 4097 - len(data))
            if not chunk or len(data) + len(chunk) > 4096:
                raise ValueError("execution acknowledgement refused")
            data += chunk
        return decode(data.decode("utf-8"))
    finally:
        selector.close()


def main() -> int:
    try:
        # Protect the real entry point before probing network/files or importing any Pi code.
        if (sys.argv[1:] or os.geteuid() != 65532 or os.getegid() != 65532
                or os.environ.get("E2_TASK_ID") != "S00-12-E2-daemon-route" or not os.environ.get("E2_RUN_ID")
                or Path(__file__).parent != Path("/probe")):
            raise ValueError("not the contained worker")
        sys.path.insert(0, "/probe")
        from probe import CHECKS, run_checks
        from rpc import JsonProcess, decode
        parent = run_checks("parent")
        child = subprocess.run(["/usr/local/bin/python3", "-I", "-B", "/probe/probe.py", "--child"],
                               env=dict(os.environ), capture_output=True, text=True, timeout=15, check=True)
        require(len(child.stdout) <= 16384 and not child.stderr)
        child_checks = decode(child.stdout)
        print(json.dumps({"schema":1, "kind":"admission", "parent":parent, "child":child_checks}), flush=True)
        require(all(set(checks) == CHECKS and all(v is True for v in checks.values()) for checks in (parent, child_checks)))
        require(execute_permission() == {"command":"execute", "task":os.environ["E2_TASK_ID"], "run":os.environ["E2_RUN_ID"]})
        for directory in ("home", "config", "cache", "agent"):
            Path("/grant", directory).mkdir(mode=0o700)
        clean_env = {k:os.environ[k] for k in ("PATH", "HOME", "LANG", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "E2_TASK_ID", "E2_RUN_ID")}
        command = ["/pi/pi", "--mode", "rpc", "--offline", "--no-session", "--agent-dir", "/grant/agent",
                   "--no-extensions", "--no-mcp", "--no-skills", "--no-prompt-templates", "--no-themes", "--no-context-files",
                   "--extension", "/probe/extension.mjs", "--tools", "rikuri_e2", "--provider", "rikuri-fixture", "--model", "fixture"]
        wire = JsonProcess(command, clean_env)
        result = drive(wire)
        print(json.dumps(result), flush=True)
        return 0
    except (OSError, ValueError, KeyError, TypeError, RuntimeError, subprocess.SubprocessError):
        print(json.dumps({"schema":1, "status":"REFUSED"}), flush=True)
        return 1


if __name__ == "__main__":
    sys.exit(main())
