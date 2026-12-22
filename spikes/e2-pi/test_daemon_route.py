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
import time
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
        # The controller's own default staging location, not a test directory: run 50964638864
        # failed because the tests staged somewhere the hosted controller did not.
        self.stage_parent = self.module.STAGE_PARENT
        self.before = self.staged_names()
        self.addCleanup(self.check_no_leftovers)

    def staged_names(self):
        return set(p.name for p in self.stage_parent.glob("e2pi-*")) if self.stage_parent.exists() else set()

    def check_no_leftovers(self):
        self.assertEqual(self.staged_names() - self.before, set(), "endpoint left staged files behind")

    def endpoint(self, task="S00-12-E2-daemon-route", run="1-1"):
        return self.module.DaemonEndpoint(self.binary, task, run)

    def test_the_default_staging_location_allows_programs(self):
        self.assertNotEqual(self.stage_parent, Path("/run"))
        probe = self.stage_parent
        while not probe.exists():
            probe = probe.parent
        self.assertFalse(os.statvfs(probe).f_flag & os.ST_NOEXEC, f"{probe} is mounted noexec")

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


FAKE = r"""#!{python} -I
import json, os, sys, time
args = sys.argv[1:]
socket_dir = os.path.dirname(args[args.index("--socket") + 1])
ready = {{"schema": 1, "status": "READY", "mode": "e2-fixture", "kernel_opened": False, "provider_calls": 0}}
done = {{"schema": 1, "status": "COMPLETE", "mode": "e2-fixture", "model_responses": 3, "cancellation_acks": 1,
        "requests_refused": 0, "kernel_opened": False, "provider_calls": 0, "cleanup_verified": True}}
mode = {mode!r}
if mode == "loose_ready":
    ready["kernel_opened"] = 0
print(json.dumps(ready), flush=True)
time.sleep(0.2)
if mode == "hang":
    time.sleep(60)
if mode == "stderr_fail":
    sys.stderr.write("rikurid-e2-fixture: E2 fixture incomplete; connection/lifetime grant exhausted\n")
    sys.exit(1)
if mode == "plant":
    open(os.path.join(socket_dir, "left-behind"), "w").close()
if mode == "loose_complete":
    done["cleanup_verified"] = 1
print(json.dumps(done), flush=True)
if mode == "extra_line":
    print(json.dumps(done), flush=True)
"""


class FakeFixtureFailClosedTests(unittest.TestCase):
    """First-party stand-ins that misbehave in one way each; the real fixture never does these."""

    def setUp(self):
        self.module = load("daemon_endpoint")
        stage = tempfile.mkdtemp(prefix="e2-route-")
        os.chmod(stage, 0o755)
        self.stage_parent = Path(stage)
        self.addCleanup(self.cleanup)

    def cleanup(self):
        # A refused close keeps staged files on purpose; the test removes its own stage as root.
        subprocess.run([*self.module.root_prefix(), "/usr/bin/rm", "-rf", "--", str(self.stage_parent)], check=True)

    def fake(self, mode):
        path = self.stage_parent / f"fake-{mode}"
        path.write_text(FAKE.format(python=sys.executable, mode=mode))
        os.chmod(path, 0o555)
        return self.module.DaemonEndpoint(path, "S00-12-E2-daemon-route", "1-1",
                                          stage_parent=self.stage_parent, lifetime=1, grace=1)

    def staged(self, endpoint):
        return endpoint.stage.exists()

    def test_loose_ready_types_are_refused(self):
        endpoint = self.fake("loose_ready")
        with self.assertRaises(self.module.Refused):
            endpoint.start()

    def test_loose_complete_types_are_refused(self):
        endpoint = self.fake("loose_complete")
        endpoint.start()
        with self.assertRaises(self.module.Refused):
            endpoint.close()
        self.assertEqual(endpoint.receipts, [])

    def test_a_trailing_report_line_is_refused(self):
        endpoint = self.fake("extra_line")
        endpoint.start()
        with self.assertRaises(self.module.Refused):
            endpoint.close()
        self.assertEqual(endpoint.receipts, [])

    def test_a_file_left_in_the_socket_directory_fails_and_is_kept(self):
        endpoint = self.fake("plant")
        endpoint.start()
        with self.assertRaises(self.module.Refused):
            endpoint.close()
        self.assertTrue((endpoint.path.parent / "left-behind").exists() if os.geteuid() == 0 else self.staged(endpoint),
                        "cleanup deleted something it did not stage")

    def test_a_fixture_outliving_its_lifetime_is_refused_and_stopped(self):
        endpoint = self.fake("hang")
        endpoint.start()
        began = time.monotonic()
        with self.assertRaises(self.module.Refused):
            endpoint.close()
        self.assertLess(time.monotonic() - began, 15)
        self.assertIsNotNone(endpoint.process.poll(), "overrunning fixture was left running")

    def test_a_well_behaved_stand_in_completes(self):
        endpoint = self.fake("ok")
        endpoint.start()
        endpoint.close()
        self.assertEqual(len(endpoint.receipts), 4)
        self.assertFalse(self.staged(endpoint))


class DiagnosticsTests(unittest.TestCase):
    """After run 50961643588 failed with only "experiment failed": failures must name where and why."""

    def setUp(self):
        self.module = load("daemon_endpoint")
        stage = tempfile.mkdtemp(prefix="e2-route-")
        os.chmod(stage, 0o755)
        self.stage_parent = Path(stage)
        self.addCleanup(lambda: subprocess.run([*self.module.root_prefix(), "/usr/bin/rm", "-rf", "--",
                                                str(self.stage_parent)], check=True))

    def test_fixture_stderr_is_kept_bounded_when_it_fails(self):
        path = self.stage_parent / "fake-stderr"
        path.write_text(FAKE.format(python=sys.executable, mode="stderr_fail"))
        os.chmod(path, 0o555)
        endpoint = self.module.DaemonEndpoint(path, "S00-12-E2-daemon-route", "1-1",
                                              stage_parent=self.stage_parent, lifetime=1, grace=1)
        endpoint.start()
        with self.assertRaises(self.module.Refused):
            endpoint.close()
        self.assertEqual(endpoint.stderr_tail,
                         "rikurid-e2-fixture: E2 fixture incomplete; connection/lifetime grant exhausted\n")

    def test_abort_stops_the_real_fixture_at_once_and_removes_its_socket(self):
        endpoint = self.module.DaemonEndpoint(fixture_binary(), "S00-12-E2-daemon-route", "1-1",
                                              stage_parent=self.stage_parent)
        endpoint.start()
        began = time.monotonic()
        endpoint.abort()
        self.assertLess(time.monotonic() - began, 10, "abort waited out the fixture lifetime")
        self.assertIsNotNone(endpoint.process.poll())
        self.assertFalse(endpoint.stage.exists(), "abort left staged files")
        self.assertEqual(endpoint.receipts, [])

    def test_cleanup_on_failure_aborts_instead_of_waiting(self):
        controller = load("controller")
        calls = []
        class Endpoint:
            def close(self):
                calls.append("close")
            def abort(self):
                calls.append("abort")
        controller.cleanup_resources(None, lambda args: "", "unused", False, Endpoint(), failing=True)
        controller.cleanup_resources(None, lambda args: "", "unused", False, Endpoint())
        self.assertEqual(calls, ["abort", "close"])

    def test_failure_report_names_the_stage_and_first_party_reason(self):
        controller = load("controller")
        report = controller.failure_report({"stage": "admission", "endpoint": None},
                                           controller.Refused("exact-profile admission failed"))
        self.assertEqual(report, {"schema": 1, "status": "REFUSED", "stage": "admission",
                                  "reason": "exact-profile admission failed"})
        endpoint_refusal = self.module.Refused("fixture grant incomplete or a request was refused")
        class Endpoint:
            stderr_tail = "x" * 5000
        report = controller.failure_report({"stage": "pi_result", "endpoint": Endpoint()}, endpoint_refusal)
        self.assertEqual(report["reason"], "fixture grant incomplete or a request was refused")
        self.assertEqual(len(report["fixture_stderr"]), 2048)
        self.assertEqual(controller.failure_report({"stage": "pull", "endpoint": None}, PermissionError(13, "no"))["reason"],
                         "PermissionError errno 13")
        self.assertEqual(controller.failure_report({"stage": "inspect", "endpoint": None}, KeyError("Mounts"))["reason"],
                         "KeyError")


class NoexecStagingTests(unittest.TestCase):
    def test_a_noexec_location_is_refused_before_anything_is_staged(self):
        module = load("daemon_endpoint")
        mount_point = Path(tempfile.mkdtemp(prefix="e2-noexec-"))
        self.addCleanup(os.rmdir, mount_point)
        subprocess.run([*module.root_prefix(), "/usr/bin/mount", "-t", "tmpfs", "-o", "noexec,size=4m,mode=0755",
                        "tmpfs", str(mount_point)], check=True)
        self.addCleanup(subprocess.run, [*module.root_prefix(), "/usr/bin/umount", str(mount_point)], check=True)
        endpoint = module.DaemonEndpoint(fixture_binary(), "S00-12-E2-daemon-route", "1-1", stage_parent=mount_point)
        with self.assertRaises(module.Refused) as refused:
            endpoint.start()
        self.assertIn("noexec", str(refused.exception))
        self.assertEqual(list(mount_point.iterdir()), [], "staged under a noexec mount")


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
