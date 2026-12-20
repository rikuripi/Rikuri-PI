"""Real-process tests for the Pi -> rikurid-e2-fixture route.

Needs the feature-built fixture binary (E2_FIXTURE_BIN) and the right to run
setpriv as root (root, or passwordless sudo on the hosted runner). Fails, not
skips, when either is missing: an unrun route test is not evidence.
"""
import importlib.util
import json
import os
import shutil
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
OPS = [("tool", "e2-canary"), ("result", "e2-result:e2-canary"),
       ("cancel", "e2-canary"), ("cancel_seen", "e2-canary")]
CLIENT = r"""
import json, socket, sys
path, task, run, ops = sys.argv[1], sys.argv[2], sys.argv[3], json.loads(sys.argv[4])
out = []
for operation, value in ops:
    try:
        with socket.socket(socket.AF_UNIX) as c:
            c.settimeout(3)
            c.connect(path)
            c.sendall(json.dumps({"task": task, "run": run, "operation": operation, "value": value}).encode() + b"\n")
            data = b""
            while not data.endswith(b"\n"):
                chunk = c.recv(4096)
                if not chunk:
                    break
                data += chunk
            out.append(json.loads(data))
    except PermissionError:
        out.append("EACCES")
print(json.dumps(out))
"""


def load(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def fixture_binary() -> Path:
    value = os.environ.get("E2_FIXTURE_BIN", "")
    path = Path(value)
    if not value or not path.is_absolute() or not path.is_file():
        raise AssertionError("E2_FIXTURE_BIN must name the feature-built rikurid-e2-fixture")
    return path


class DaemonRouteTests(unittest.TestCase):
    def setUp(self):
        self.module = load("daemon_endpoint")
        self.binary = fixture_binary()
        stage = tempfile.mkdtemp(prefix="e2-route-")
        os.chmod(stage, 0o755)
        self.stage_parent = Path(stage)
        self.addCleanup(self.remove_stage_parent)

    def remove_stage_parent(self):
        leftovers = list(self.stage_parent.iterdir())
        self.stage_parent.rmdir()
        self.assertEqual(leftovers, [], "endpoint left staged files behind")

    def endpoint(self, task="S00-12-E2-daemon-route", run="1-1"):
        return self.module.DaemonEndpoint(self.binary, task, run, stage_parent=self.stage_parent)

    def client(self, endpoint, uid, ops, task="S00-12-E2-daemon-route", run="1-1"):
        command = [*self.module.root_prefix(), "/usr/bin/setpriv", f"--reuid={uid}", f"--regid={uid}",
                   "--clear-groups", "--no-new-privs", "--", sys.executable, "-I", "-c", CLIENT,
                   str(endpoint.path), task, run, json.dumps(ops)]
        result = subprocess.run(command, capture_output=True, text=True, timeout=20, check=False)
        self.assertEqual(result.returncode, 0, result.stderr)
        return json.loads(result.stdout)

    def test_pi_uid_gets_the_whole_grant_from_the_real_fixture(self):
        endpoint = self.endpoint()
        endpoint.start()
        try:
            self.assertEqual(endpoint.path.parent.stat().st_uid, 65532)
            replies = self.client(endpoint, 65532, OPS)
        finally:
            endpoint.close()
        self.assertEqual([r["kind"] for r in replies], ["tool", "text", "tool", "ack"])
        self.assertEqual(replies[1], {"kind": "text", "text": "E2_RESULT_OK"})
        self.assertEqual([r["operation"] for r in endpoint.receipts], [op for op, _ in OPS])
        self.assertEqual(endpoint.errors, 0)
        self.assertEqual(endpoint.report["status"], "COMPLETE")
        self.assertFalse(endpoint.report["kernel_opened"])
        self.assertEqual(endpoint.report["provider_calls"], 0)

    def test_pi_wire_client_accepts_the_fixture_bytes(self):
        """Pi's own extension client, not a test client, reads the rikurid fixture's replies."""
        # A world-readable copy: UID 65532 may not be able to traverse the checkout's home directory.
        copy = Path(tempfile.mkdtemp(prefix="e2-wire-"))
        self.addCleanup(shutil.rmtree, copy)
        os.chmod(copy, 0o755)
        shutil.copyfile(HERE / "wire-client.mjs", copy / "wire-client.mjs")
        os.chmod(copy / "wire-client.mjs", 0o444)
        script = ("import {fixtureRequest, validateReply} from " + json.dumps((copy / "wire-client.mjs").as_uri()) + ";"
                  "const [path, task, run] = process.argv.slice(1); const out = [];"
                  "for (const [op, v] of " + json.dumps(OPS) + ") "
                  "out.push(validateReply(await fixtureRequest(op, v, {socketPath: path, task, run}), op));"
                  "console.log(JSON.stringify(out));")
        node = shutil.which("node")
        self.assertIsNotNone(node, "node is required for the wire-client route test")
        endpoint = self.endpoint()
        endpoint.start()
        try:
            result = subprocess.run([*self.module.root_prefix(), "/usr/bin/setpriv", "--reuid=65532", "--regid=65532",
                                     "--clear-groups", "--no-new-privs", "--", node, "--input-type=module", "-e", script,
                                     str(endpoint.path), "S00-12-E2-daemon-route", "1-1"],
                                    capture_output=True, text=True, timeout=20, check=False, cwd="/")
        finally:
            endpoint.close()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual([r["kind"] for r in json.loads(result.stdout)], ["tool", "text", "tool", "ack"])
        self.assertEqual(endpoint.errors, 0)

    def test_another_uid_is_refused_by_the_kernel_before_the_fixture(self):
        endpoint = self.endpoint()
        endpoint.start()
        try:
            self.assertEqual(self.client(endpoint, 65533, OPS[:1]), ["EACCES"])
            self.client(endpoint, 65532, OPS)
        finally:
            endpoint.close()
        # The refused peer never reached the fixture: nothing counted as refused there.
        self.assertEqual(endpoint.report["requests_refused"], 0)
        self.assertEqual(endpoint.errors, 0)

    def test_a_forged_request_makes_the_route_fail_closed(self):
        endpoint = self.endpoint()
        endpoint.start()
        try:
            forged = self.client(endpoint, 65532, OPS[:1], task="forged-task")
            self.assertEqual(forged, [{"kind": "refused"}])
            self.client(endpoint, 65532, OPS)
        finally:
            with self.assertRaises(self.module.Refused):
                endpoint.close()
        self.assertEqual(endpoint.receipts, [])

    def test_no_ready_line_refuses_and_cleans_up(self):
        endpoint = self.module.DaemonEndpoint(Path("/bin/true"), "S00-12-E2-daemon-route", "1-1",
                                              stage_parent=self.stage_parent)
        with self.assertRaises(self.module.Refused):
            endpoint.start()
        endpoint.close_quietly()

    def test_identity_the_fixture_would_refuse_is_rejected_before_staging(self):
        with self.assertRaises(self.module.Refused):
            self.module.DaemonEndpoint(self.binary, "S00.12-E2-standalone", "1-1", stage_parent=self.stage_parent)


class ControllerRouteTests(unittest.TestCase):
    def test_old_standalone_authorization_is_refused(self):
        controller = load("controller")
        env = {"GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": "github-hosted", "RUNNER_OS": "Linux",
               "RUNNER_ARCH": "X64", "GITHUB_REPOSITORY": "rikuripi/Rikuri-PI", "GITHUB_REF": "refs/heads/main",
               "GITHUB_EVENT_NAME": "workflow_dispatch", "GITHUB_WORKFLOW_REF": controller.WORKFLOW_REF,
               "GITHUB_ACTOR": "rikuripi", "GITHUB_SHA": "a" * 40, "GITHUB_RUN_ID": "1", "GITHUB_RUN_ATTEMPT": "1"}
        with self.assertRaises(controller.Refused):
            controller.require_context(dict(env, E2_EXECUTION_AUTHORIZATION="execute-reviewed-standalone"))
        controller.require_context(dict(env, E2_EXECUTION_AUTHORIZATION="execute-reviewed-daemon-route"))
        self.assertEqual(controller.TASK, "S00-12-E2-daemon-route")


if __name__ == "__main__":
    unittest.main()
