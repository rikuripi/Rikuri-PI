"""First-party E2 preparation tests; fixtures never establish live Pi behavior."""
import importlib.util
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent


def load(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    if spec is None or spec.loader is None:
        raise RuntimeError("test loader missing")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class EntryTests(unittest.TestCase):
    def test_host_refuses_before_prefetch_or_docker(self):
        result = subprocess.run([sys.executable, "-I", "-B", str(HERE / "controller.py"), "--run"],
                                env={}, capture_output=True, text=True, timeout=10, check=False)
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(json.loads(result.stdout), {"schema": 1, "status": "REFUSED", "stage": "context", "reason": "not the approved E2 manual workflow"})
        self.assertEqual(result.stderr, "")


class ProfileTests(unittest.TestCase):
    def test_exact_profile_rejects_weakening(self):
        self.assertTrue((HERE / "runtime_profile.py").is_file(), "missing exact Pi profile")
        import copy
        module = load("runtime_profile")
        root = Path("/owned-fixture")
        sources = module.mount_sources(root / "release/pi", root / "model.sock", root / "source")
        env = {key: "fixture" for key in module.HOST_KEYS}
        env.update(E2_TASK_ID="S00.12-E2-standalone", E2_RUN_ID="123-1")
        command = module.container_command("fixture", sources, env)
        for flag in ("--network=none", "--read-only", "--cap-drop=ALL", "--memory=512m", "--log-driver=none"):
            self.assertIn(flag, command)
        snapshot = {
            "Image": module.IMAGE_CONFIG_ID,
            "Config": {"Image": module.IMAGE, "User": "65532:65532", "Entrypoint": None,
                       "Cmd": ["python3", "-I", "-B", "/probe/worker.py"],
                       "Env": [f"{k}={v}" for k, v in module.worker_env(env).items()]
                              + ["GPG_KEY=public-image-fixture", "PYTHON_VERSION=3.12.16", "PYTHON_SHA256=fixture"]},
            "HostConfig": {"NetworkMode": "none", "ReadonlyRootfs": True, "Privileged": False,
                           "CapDrop": ["ALL"], "CapAdd": None, "PidsLimit": 64,
                           "Memory": 536870912, "MemorySwap": 536870912, "NanoCpus": 1000000000,
                           "PidMode": "", "IpcMode": "none", "UTSMode": "", "UsernsMode": "",
                           "CgroupnsMode": "private", "Devices": [], "DeviceRequests": None,
                           "Binds": None, "VolumesFrom": None, "GroupAdd": None, "Tmpfs": module.TMPFS,
                           "SecurityOpt": ["no-new-privileges=true", "apparmor=docker-default"],
                           "Ulimits": [{"Name": "nofile", "Soft": 128, "Hard": 128}],
                           "LogConfig": {"Type": "none", "Config": {}}},
            "Mounts": [{"Type": "bind", "Source": str(src), "Destination": dst,
                        "RW": False, "Propagation": "rprivate"} for dst, src in sources.items()],
        }
        module.validate_container(snapshot, sources, env)
        for section, key, bad in (("HostConfig", "NetworkMode", "host"),
                                  ("HostConfig", "Memory", 0), ("HostConfig", "Privileged", True), ("HostConfig", "Privileged", 0),
                                  ("Config", "User", "0")):
            changed = copy.deepcopy(snapshot)
            changed[section][key] = bad
            with self.assertRaises(ValueError):
                module.validate_container(changed, sources, env)
        changed = copy.deepcopy(snapshot)
        changed["Mounts"][0]["RW"] = True
        with self.assertRaises(ValueError):
            module.validate_container(changed, sources, env)
        changed = copy.deepcopy(snapshot)
        changed["Config"]["Env"].append("UNAPPROVED_FIXTURE=value")
        with self.assertRaises(ValueError):
            module.validate_container(changed, sources, env)


class ArtifactTests(unittest.TestCase):
    def test_static_archive_validation_and_extraction_are_bounded(self):
        import hashlib
        import io
        import tarfile
        self.assertTrue((HERE / "artifact.py").is_file(), "missing safe artifact reader")
        artifact = load("artifact")
        with tempfile.TemporaryDirectory(prefix="e2-artifact-") as directory:
            root = Path(directory)
            path = root / "fixture.tgz"
            binary = b"\x7fELF\x02\x01" + b"\0" * 12 + b"\x3e\0" + b"unit fixture, not Pi"
            def fixture(name="pi/pi", kind=tarfile.REGTYPE):
                with tarfile.open(path, "w:gz") as archive:
                    member = tarfile.TarInfo(name)
                    member.type = kind
                    member.size = len(binary) if kind == tarfile.REGTYPE else 0
                    member.linkname = "/outside" if kind == tarfile.SYMTYPE else ""
                    archive.addfile(member, io.BytesIO(binary) if member.size else None)
                return hashlib.sha256(path.read_bytes()).hexdigest()
            digest = fixture()
            entries = artifact.inspect_archive(path, digest)
            self.assertEqual(entries, ["pi/pi"])
            target = root / "extracted"
            artifact.extract_archive(path, target, digest)
            self.assertEqual((target / "pi/pi").read_bytes(), binary)
            self.assertEqual((target / "pi/pi").stat().st_mode & 0o777, 0o555)
            with self.assertRaises(ValueError):
                artifact.inspect_archive(path, "0" * 64)
            for name, kind in (("pi/../../escape", tarfile.REGTYPE), ("/pi/pi", tarfile.REGTYPE),
                               ("other/pi", tarfile.REGTYPE), ("pi/link", tarfile.SYMTYPE),
                               ("pi/device", tarfile.CHRTYPE)):
                with self.subTest(name=name, kind=kind):
                    digest = fixture(name, kind)
                    with self.assertRaises(ValueError):
                        artifact.inspect_archive(path, digest)
            self.assertFalse((root / "escape").exists())


class WorkflowTests(unittest.TestCase):
    def test_manual_workflow_never_runs_on_push_or_pull_request(self):
        path = HERE.parent.parent / ".github/workflows/e2-pi.yml"
        self.assertTrue(path.is_file(), "missing independent manual workflow")
        workflow = json.loads(path.read_text())
        self.assertEqual(set(workflow["on"]), {"workflow_dispatch"})
        self.assertEqual(workflow["permissions"], {"contents":"read"})
        self.assertFalse(workflow["concurrency"]["cancel-in-progress"])
        job = workflow["jobs"]["probe"]
        self.assertEqual(job["runs-on"], "ubuntu-24.04")
        self.assertEqual(job["timeout-minutes"], 20)
        self.assertIn("execute-reviewed-daemon-route", job["if"])
        self.assertNotIn("execute-reviewed-standalone", json.dumps(workflow))
        self.assertIn("github.actor == 'rikuripi'", job["if"])
        self.assertFalse(job["steps"][0]["with"]["persist-credentials"])
        self.assertEqual(job["steps"][-1]["run"], "python3 -I -B spikes/e2-pi/controller.py --run")
        self.assertTrue(all("upload-artifact" not in step.get("uses", "") for step in job["steps"]))


class ExtensionTests(unittest.TestCase):
    def test_first_party_wire_fixture(self):
        for name in ("extension.mjs", "wire-client.mjs", "test-wire.mjs"):
            self.assertTrue((HERE / name).is_file(), f"missing {name}")
        result = subprocess.run(["node", "--test", str(HERE / "test-wire.mjs")], capture_output=True,
                                text=True, timeout=15)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)


class ControllerTests(unittest.TestCase):
    def test_cleanup_survives_wire_close_failure(self):
        module = load("controller")
        self.assertTrue(hasattr(module, "cleanup_resources"), "missing failure-safe cleanup")
        calls = []
        class Wire:
            def close(self):
                raise RuntimeError("fixture close failure")
        class Broker:
            def close(self):
                calls.append("broker-close")
        def docker(args):
            calls.append(args)
            return ""
        with self.assertRaises(RuntimeError):
            module.cleanup_resources(Wire(), docker, "task-owned-name", True, Broker())
        self.assertEqual(calls, [["container", "rm", "--force", "task-owned-name"],
                                ["container", "ls", "--all", "--filter", "name=^/task-owned-name$", "--format", "{{.Names}}"],
                                "broker-close"])


class WorkerTests(unittest.TestCase):
    def test_real_first_party_rpc_child_drives_tool_result_and_abort(self):
        self.assertTrue((HERE / "worker.py").is_file(), "missing RPC drive worker")
        worker = load("worker")
        rpc = load("rpc")
        program = '''import json,sys
messages=[{"role":"toolResult","toolCallId":"e2-normal","toolName":"rikuri_e2","isError":False,"content":[{"type":"text","text":"e2-result:e2-canary"}]}, {"role":"assistant","content":[{"type":"text","text":"E2_RESULT_OK"}]}]
def emit(x): print(json.dumps(x),flush=True)
for line in sys.stdin:
 x=json.loads(line); c=x["type"]; data={}
 if c=="get_state": data={"model":{"provider":"rikuri-fixture","id":"fixture"},"isStreaming":False,"isCompacting":False,"pendingMessageCount":0}
 if c=="get_messages": data={"messages":messages}
 emit({"type":"response","command":c,"id":x["id"],"success":True,"data":data})
 if c=="prompt":
  cancel=x["message"]=="E2_CANCEL"
  emit({"type":"tool_execution_start","toolName":"rikuri_e2","toolCallId":"e2-cancel" if cancel else "e2-normal","args":{"mode":"block" if cancel else "normal","value":"e2-canary"}})
  if not cancel:
   emit({"type":"tool_execution_end","toolName":"rikuri_e2","toolCallId":"e2-normal","isError":False,"result":{"content":[{"type":"text","text":"e2-result:e2-canary"}]}})
   emit({"type":"agent_end"})
 if c=="abort":
  emit({"type":"tool_execution_end","toolName":"rikuri_e2","toolCallId":"e2-cancel","isError":True,"result":{}})
  emit({"type":"agent_end"})
'''
        wire = rpc.JsonProcess([sys.executable, "-I", "-B", "-c", program], {})
        try:
            result = worker.drive(wire)
            self.assertTrue(result["tool_result_verified"])
            self.assertTrue(result["idle_after_abort"])
            self.assertTrue(result["pi_shutdown_clean"])
            self.assertIn("trace", result, "missing bounded actual wire trace")
            self.assertEqual(len(result["trace"]), 5)
            controller = load("controller")
            controller.validate_result(result)
            result["trace"][0]["toolName"] = "unexpected"
            with self.assertRaises(controller.Refused):
                controller.validate_result(result)
        finally:
            wire.close()

    def test_worker_and_probe_expect_the_controller_task_id(self):
        # Run 50966603004: the controller sent a new task id while the worker and probe
        # still required the old one, so admission was refused before Pi started.
        import ast
        controller = load("controller")
        for name in ("worker.py", "probe.py"):
            tree = ast.parse((HERE / name).read_text())
            expected = []
            for node in ast.walk(tree):
                if (isinstance(node, ast.Compare) and isinstance(node.left, ast.Call)
                        and ast.unparse(node.left) == "os.environ.get('E2_TASK_ID')"):
                    expected += [c.value for c in node.comparators if isinstance(c, ast.Constant)]
            self.assertEqual(expected, [controller.TASK], name)

    def test_profile_probe_and_worker_refuse_ordinary_host(self):
        for name in ("worker.py", "probe.py"):
            self.assertTrue((HERE / name).is_file(), f"missing {name}")
            result = subprocess.run([sys.executable, "-I", "-B", str(HERE / name)], env={},
                                    capture_output=True, text=True, timeout=10)
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertEqual(json.loads(result.stdout), {"schema":1, "status":"REFUSED"})
        probe = load("probe")
        self.assertTrue(probe.resource_checks("536870912", "64", "100000 100000", "0"))
        self.assertFalse(probe.resource_checks("134217728", "64", "100000 100000", "0"))
        controller = load("controller")
        valid = {"schema":1, "kind":"admission", "parent":{k:True for k in probe.CHECKS},
                 "child":{k:True for k in probe.CHECKS}}
        controller.validate_admission(valid, probe.CHECKS)
        valid["child"].pop("resource_limits")
        with self.assertRaises(controller.Refused):
            controller.validate_admission(valid, probe.CHECKS)


class RPCTests(unittest.TestCase):
    def test_real_child_deadline_and_command_byte_budget(self):
        module = load("rpc")
        program = "import sys\nfor line in sys.stdin: pass\n"
        wire = module.JsonProcess([sys.executable, "-I", "-B", "-c", program], {})
        try:
            with self.assertRaises(ValueError):
                wire.send({"oversized":"x" * 4096})
            with self.assertRaises(TimeoutError):
                wire.request("unanswered", {}, timeout=0.05)
        finally:
            self.assertTrue(wire.close())

    def test_wrong_command_response_is_not_accepted(self):
        module = load("rpc")
        program = ('import json,sys\nfor line in sys.stdin:\n'
                   ' x=json.loads(line); print(json.dumps({"type":"response","id":x["id"],"command":"wrong","success":True}),flush=True)\n')
        wire = module.JsonProcess([sys.executable, "-I", "-B", "-c", program], {})
        try:
            with self.assertRaises(ValueError):
                wire.request("get_state", {})
        finally:
            wire.close()

    def test_bounded_wire_rejects_invalid_data_and_keeps_early_events(self):
        self.assertTrue((HERE / "rpc.py").is_file(), "missing bounded RPC transport")
        module = load("rpc")
        program = ('import json,sys\n'
                   'for line in sys.stdin:\n'
                   ' x=json.loads(line)\n'
                   ' print(json.dumps({"type":"early"}),flush=True)\n'
                   ' print(json.dumps({"type":"response","id":x["id"],"command":x["type"],"success":True}),flush=True)\n')
        wire = module.JsonProcess([sys.executable, "-I", "-B", "-c", program], {})
        try:
            response = wire.request("fixture_command", {})
            self.assertTrue(response["success"])
            self.assertEqual(wire.wait_for(lambda x: x.get("type") == "early")["type"], "early")
        finally:
            self.assertTrue(wire.close())
        for bad in ('{"x":1,"x":2}', '{"x":NaN}', '[]'):
            with self.assertRaises(ValueError):
                module.decode(bad)


class BrokerTests(unittest.TestCase):
    def policy(self):
        self.assertTrue((HERE / "broker.py").is_file(), "missing grant-bound model fixture")
        return load("broker")

    def test_cancellation_ack_and_cleanup_ownership(self):
        module = self.policy()
        with tempfile.TemporaryDirectory(prefix="e2-policy-") as directory:
            path = Path(directory) / "unowned-fixture"
            path.write_text("preserve fixture")
            broker = module.Broker(path, "task", "run", os.getuid())
            broker.close()
            self.assertTrue(path.exists(), "close removed a path it never bound")
            path.unlink()
            broker = module.Broker(path, "task", "run", os.getuid())
            try:
                for operation, value in (("tool", "e2-canary"), ("result", "e2-result:e2-canary"),
                                         ("cancel", "e2-canary"), ("cancel_seen", "e2-canary")):
                    reply = broker.reply({"task":"task", "run":"run", "operation":operation, "value":value}, os.getuid())
                self.assertEqual(reply, {"kind":"ack"})
                self.assertEqual(len(broker.receipts), 4)
                with self.assertRaises(ValueError):
                    broker.reply({"task":"task", "run":"run", "operation":"cancel_seen", "value":"e2-canary"}, os.getuid())
            finally:
                broker.close()

    def test_broker_stops_at_connection_budget(self):
        module = self.policy()
        with tempfile.TemporaryDirectory(prefix="e2-budget-") as directory:
            broker = module.Broker(Path(directory) / "socket", "task", "run", os.getuid())
            broker.start()
            try:
                for _ in range(17):
                    with socket.socket(socket.AF_UNIX) as client:
                        client.settimeout(2); client.connect(str(broker.path)); client.sendall(b"{}\n")
                        self.assertEqual(json.loads(client.recv(4096)), {"error":"REFUSED"})
                broker.thread.join(timeout=1)
                self.assertFalse(broker.thread.is_alive(), "connection budget did not stop service")
            finally:
                broker.close()

    def test_grant_sequence_and_budget_are_checked_before_response(self):
        module = self.policy()
        broker = module.Broker(Path("/not-started"), "fixture-task", "fixture-run", os.getuid())
        self.addCleanup(broker.close)
        def request(operation, value="e2-canary"):
            return {"task": "fixture-task", "run": "fixture-run", "operation": operation, "value": value}
        for changed, uid in ((dict(request("tool"), task="forged"), os.getuid()),
                             (request("tool"), os.getuid() + 1),
                             (dict(request("tool"), approval=True), os.getuid()),
                             (request("cancel"), os.getuid())):
            with self.assertRaises(ValueError):
                broker.reply(changed, uid)
            self.assertEqual(len(broker.receipts), 0)
        self.assertEqual(broker.reply(request("tool"), os.getuid())["arguments"]["mode"], "normal")
        self.assertEqual(broker.reply(request("result", "e2-result:e2-canary"), os.getuid()), {"kind": "text", "text": "E2_RESULT_OK"})
        self.assertEqual(broker.reply(request("cancel"), os.getuid())["arguments"]["mode"], "block")
        with self.assertRaises(ValueError):
            broker.reply(request("tool"), os.getuid())
        self.assertEqual(len(broker.receipts), 3)

    def test_real_owned_unix_socket_binds_peer_and_rejects_bad_json(self):
        import socket
        module = self.policy()
        with tempfile.TemporaryDirectory(prefix="e2-uds-") as directory:
            path = Path(directory) / "model.sock"
            broker = module.Broker(path, "fixture-task", "fixture-run", os.getuid())
            broker.start()
            try:
                with socket.socket(socket.AF_UNIX) as client:
                    client.settimeout(3)
                    client.connect(str(path))
                    client.sendall(json.dumps({"task": "fixture-task", "run": "fixture-run", "operation": "tool", "value": "e2-canary"}).encode() + b"\n")
                    self.assertEqual(json.loads(client.recv(4096))["kind"], "tool")
                with socket.socket(socket.AF_UNIX) as client:
                    client.settimeout(3)
                    client.connect(str(path))
                    client.sendall(b'{"task":"x","task":"fixture-task"}\n')
                    self.assertEqual(json.loads(client.recv(4096)), {"error": "REFUSED"})
                self.assertEqual(broker.errors, 1)
            finally:
                broker.close()
            self.assertFalse(path.exists())
            self.assertFalse(broker.thread.is_alive())


if __name__ == "__main__":
    unittest.main(verbosity=2)