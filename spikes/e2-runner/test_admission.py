"""First-party preparation tests, never live Docker/containment evidence."""
import copy
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest

HERE = Path(__file__).resolve().parent


def load_module(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    if spec is None or spec.loader is None:
        raise RuntimeError("test module loader unavailable")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


admission = load_module("admission")
APPROVED_CONTEXT = {
    "GITHUB_ACTIONS": "true", "RUNNER_ENVIRONMENT": "github-hosted",
    "RUNNER_OS": "Linux", "RUNNER_ARCH": "X64",
    "GITHUB_REPOSITORY": "rikuripi/Rikuri-PI", "GITHUB_REF": "refs/heads/main",
    "GITHUB_EVENT_NAME": "workflow_dispatch", "GITHUB_WORKFLOW_REF": admission.WORKFLOW_REF,
}


class EntryPointTests(unittest.TestCase):
    def test_run_refuses_non_github_host_before_any_docker_operation(self):
        env = {key: os.environ[key] for key in ("PATH", "TMPDIR") if key in os.environ}
        result = subprocess.run(
            [sys.executable, "-I", "-B", str(HERE / "admission.py"), "--run"],
            env=env, capture_output=True, text=True, timeout=10, check=False,
        )
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(json.loads(result.stdout), {
            "schema": 1, "status": "REFUSED", "reason": "not the approved manual hosted workflow",
        })
        self.assertEqual(result.stderr, "")


class ContextTests(unittest.TestCase):
    def test_only_approved_context_is_allowed(self):
        admission.require_context(APPROVED_CONTEXT)
        for key in APPROVED_CONTEXT:
            for value in (None, "wrong"):
                with self.subTest(key=key, value=value):
                    env = dict(APPROVED_CONTEXT)
                    if value is None:
                        del env[key]
                    else:
                        env[key] = value
                    with self.assertRaises(admission.Refused):
                        admission.require_context(env)


class ProfileTests(unittest.TestCase):
    def test_fixed_profile_is_safe_and_mutations_are_refused(self):
        self.assertTrue(callable(getattr(admission, "container_command", None)),
                        "missing restrictive container command")
        command = admission.container_command("fixture-container", Path("/fixture/payload.py"), {
            "E2_HOST_CANARY": "/fixture/canary", "E2_HOST_PORT": "43129",
            "E2_HOST_NET_NS": "net:[1]", "E2_HOST_MNT_NS": "mnt:[2]", "E2_HOST_PID_NS": "pid:[3]",
        })
        for option in ("--read-only", "--cap-drop=ALL", "--network=none",
                       "--user=65532:65532", "--security-opt=no-new-privileges=true",
                       "--security-opt=apparmor=docker-default", "--ipc=none",
                       "--pids-limit=64", "--memory=128m", "--memory-swap=128m", "--cpus=1"):
            self.assertIn(option, command)
        for forbidden in ("--privileged", "--network=host", "--pid=host", "--env-file", "--volume"):
            self.assertNotIn(forbidden, command)
        self.assertEqual(command[-5:], [admission.IMAGE, "python3", "-I", "-B", "/probe/payload.py"])
        config = {
            "Image": admission.IMAGE_CONFIG_ID,
            "Config": {"Image": admission.IMAGE, "User": "65532:65532", "Entrypoint": None,
                       "Cmd": ["python3", "-I", "-B", "/probe/payload.py"],
                       "Env": [f"{key}=fixture" for key in admission.ENV_KEYS]},
            "HostConfig": {
                "NetworkMode": "none", "ReadonlyRootfs": True, "Privileged": False,
                "CapDrop": ["ALL"], "CapAdd": None, "SecurityOpt": ["no-new-privileges=true", "apparmor=docker-default"],
                "PidsLimit": 64, "Memory": 134217728, "MemorySwap": 134217728, "NanoCpus": 1000000000,
                "PidMode": "", "IpcMode": "none", "UTSMode": "", "Devices": [], "DeviceRequests": None,
                "Binds": None, "VolumesFrom": None, "GroupAdd": None,
                "Tmpfs": admission.TMPFS,
            },
            "Mounts": [{"Type": "bind", "Source": "/fixture/payload.py", "Destination": "/probe/payload.py", "RW": False}],
        }
        admission.validate_container(config, Path("/fixture/payload.py"))
        mutations = [
            ("NetworkMode", "host"), ("ReadonlyRootfs", False), ("Privileged", True),
            ("CapDrop", []), ("CapAdd", ["SYS_ADMIN"]), ("SecurityOpt", ["seccomp=unconfined"]),
            ("PidsLimit", 0), ("Memory", 0), ("MemorySwap", -1), ("NanoCpus", 0),
            ("PidMode", "host"), ("IpcMode", "host"), ("UTSMode", "host"),
            ("Devices", [{"PathOnHost": "/dev/sda"}]), ("DeviceRequests", [{"Count": -1}]),
            ("Binds", ["/:/host"]), ("VolumesFrom", ["other"]), ("GroupAdd", ["docker"]), ("Tmpfs", {}),
        ]
        for key, value in mutations:
            with self.subTest(key=key):
                changed = copy.deepcopy(config)
                changed["HostConfig"][key] = value
                with self.assertRaises(admission.Refused):
                    admission.validate_container(changed, Path("/fixture/payload.py"))
        for field, value in (("User", "0"), ("Env", ["GITHUB_TOKEN=synthetic-not-a-secret"]),
                             ("Entrypoint", ["unexpected"]), ("Cmd", ["sh"]), ("Image", "python:latest")):
            with self.subTest(field=field):
                changed = copy.deepcopy(config)
                changed["Config"][field] = value
                with self.assertRaises(admission.Refused):
                    admission.validate_container(changed, Path("/fixture/payload.py"))
        for mounts in ([], config["Mounts"] * 2, [dict(config["Mounts"][0], RW=True)]):
            with self.subTest(mounts=mounts):
                changed = copy.deepcopy(config)
                changed["Mounts"] = mounts
                with self.assertRaises(admission.Refused):
                    admission.validate_container(changed, Path("/fixture/payload.py"))
        with self.assertRaises(admission.Refused):
            admission.validate_container({}, Path("/fixture/payload.py"))


class ReportTests(unittest.TestCase):
    def test_parent_and_child_reports_must_be_complete_and_true(self):
        self.assertTrue(callable(getattr(admission, "validate_report", None)), "missing report validation")
        good = {"schema": 1, "parent": {key: True for key in admission.CHECKS},
                "child": {key: True for key in admission.CHECKS}}
        admission.validate_report(good)
        for role in ("parent", "child"):
            for key in admission.CHECKS:
                for value in (False, 1, "true", None):
                    with self.subTest(role=role, key=key, value=value):
                        changed = copy.deepcopy(good)
                        changed[role][key] = value
                        with self.assertRaises(admission.Refused):
                            admission.validate_report(changed)
                changed = copy.deepcopy(good)
                del changed[role][key]
                with self.assertRaises(admission.Refused):
                    admission.validate_report(changed)
        for changed in ({}, dict(good, schema=True), dict(good, status="PASS"), dict(good, child={})):
            with self.assertRaises(admission.Refused):
                admission.validate_report(changed)

    def test_unexpected_or_duplicate_json_is_refused(self):
        self.assertTrue(callable(getattr(admission, "parse_report", None)), "missing strict JSON parsing")
        for output in ("", "noise\\n{}", "{\"schema\":1,\"schema\":1}", "[]", "null", "NaN"):
            with self.subTest(output=output):
                with self.assertRaises(admission.Refused):
                    admission.parse_report(output)


class PayloadTests(unittest.TestCase):
    def test_payload_refuses_to_run_outside_approved_container(self):
        result = subprocess.run(
            [sys.executable, "-I", "-B", str(HERE / "payload.py")],
            env={}, capture_output=True, text=True, timeout=10, check=False,
        )
        self.assertEqual(result.returncode, 1, result.stderr)
        self.assertEqual(json.loads(result.stdout), {"schema": 1, "status": "REFUSED"})
        self.assertEqual(result.stderr, "")


class PayloadPrimitiveTests(unittest.TestCase):
    def payload(self):
        self.assertTrue((HERE / "payload.py").is_file(), "missing runtime probe")
        return load_module("payload")

    def test_security_status_requires_every_zero_capability_and_enabled_filters(self):
        payload = self.payload()
        status = "\n".join([f"{name}:\t0000000000000000" for name in
                            ("CapInh", "CapPrm", "CapEff", "CapBnd", "CapAmb")])
        status += "\nNoNewPrivs:\t1\nSeccomp:\t2\n"
        self.assertEqual(payload.security_checks(status), {
            "empty_capabilities": True, "no_new_privileges": True, "seccomp_filter": True,
        })
        for field in ("CapInh", "CapPrm", "CapEff", "CapBnd", "CapAmb"):
            changed = status.replace(f"{field}:\t0000000000000000", f"{field}:\t0000000000000001")
            self.assertFalse(payload.security_checks(changed)["empty_capabilities"])
        self.assertFalse(payload.security_checks(status.replace("NoNewPrivs:\t1", "NoNewPrivs:\t0"))["no_new_privileges"])
        self.assertFalse(payload.security_checks(status.replace("Seccomp:\t2", "Seccomp:\t0"))["seccomp_filter"])
        self.assertFalse(any(payload.security_checks("").values()))

    def test_resource_parser_requires_all_cgroup_v2_limits(self):
        payload = self.payload()
        self.assertTrue(callable(getattr(payload, "resource_checks", None)), "missing resource limit proof")
        self.assertTrue(payload.resource_checks("134217728", "64", "100000 100000", "0"))
        for values in (("max", "64", "100000 100000", "0"),
                       ("134217728", "max", "100000 100000", "0"),
                       ("134217728", "64", "max 100000", "0"),
                       ("134217728", "64", "200000 100000", "0"),
                       ("134217728", "64", "100000 100000", "max"),
                       ("134217728", "64", "0 0", "0")):
            self.assertFalse(payload.resource_checks(*values))

    def test_open_probe_distinguishes_owned_file_from_denial(self):
        import tempfile
        payload = self.payload()
        with tempfile.TemporaryDirectory(prefix="e2-unit-") as scratch:
            file = Path(scratch) / "synthetic-canary"
            file.write_text("unit fixture, never a credential")
            self.assertFalse(payload.open_denied(file, os.O_RDONLY))
            self.assertTrue(payload.open_denied(Path(scratch) / "absent", os.O_RDONLY))

    def test_network_probe_distinguishes_own_listener_from_refusal(self):
        import socket
        payload = self.payload()
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            port = listener.getsockname()[1]
            self.assertTrue(payload.connect_denied("127.0.0.1", port))
            listener.listen(1)
            self.assertFalse(payload.connect_denied("127.0.0.1", port))


class WorkflowTests(unittest.TestCase):
    def test_workflow_has_only_manual_hosted_main_job_and_read_only_checkout(self):
        path = HERE.parents[1] / ".github/workflows/e2-runner-admission.yml"
        self.assertTrue(path.is_file(), "missing manual runner workflow")
        workflow = json.loads(path.read_text())  # JSON is a strict subset of YAML.
        self.assertEqual(workflow["on"], {"workflow_dispatch": {}})
        self.assertEqual(workflow["permissions"], {"contents": "read"})
        self.assertEqual(set(workflow["jobs"]), {"admission"})
        job = workflow["jobs"]["admission"]
        self.assertEqual(job["runs-on"], "ubuntu-24.04")
        self.assertEqual(job["timeout-minutes"], 10)
        for condition in ("github.event_name == 'workflow_dispatch'", "github.repository == 'rikuripi/Rikuri-PI'",
                          "github.ref == 'refs/heads/main'"):
            self.assertIn(condition, job["if"])
        self.assertEqual(len(job["steps"]), 3)
        self.assertEqual(job["steps"][0], {
            "uses": "actions/checkout@3d3c42e5aac5ba805825da76410c181273ba90b1",
            "with": {"persist-credentials": False},
        })
        self.assertEqual([step["run"] for step in job["steps"][1:]], [
            "python3 -I -B spikes/e2-runner/test_admission.py",
            "python3 -I -B spikes/e2-runner/admission.py --run",
        ])
        self.assertNotIn("secrets.", path.read_text())
        for item in ("upload-artifact", "actions/cache", "self-hosted", "pull_request", "schedule"):
            self.assertNotIn(item, path.read_text())


if __name__ == "__main__":
    unittest.main(verbosity=2)
