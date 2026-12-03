"""Read-only regressions against the exact cached release artifacts; no Pi execution."""
import importlib.util
import json
import os
from pathlib import Path
import unittest


class AuditTests(unittest.TestCase):
    def test_source_and_installer_resolve_fixed_ws(self):
        root = Path(os.environ["PI_WS_FIX_ROOT"])
        target = "8.23.1"
        for path in ("package.json", "packages/coding-agent/package.json",
                     "packages/coding-agent/install-lock/package.json"):
            manifest = json.loads((root / path).read_text())
            self.assertEqual(manifest["overrides"].get("ws"), target, path)
        for path in ("package-lock.json", "packages/coding-agent/install-lock/package-lock.json"):
            lock = json.loads((root / path).read_text())
            ws = lock["packages"]["node_modules/ws"]
            self.assertEqual(ws["version"], target, path)
            self.assertEqual(ws["resolved"], "https://registry.npmjs.org/ws/-/ws-8.23.1.tgz", path)
            self.assertEqual(ws["integrity"],
                             "sha512-1rzWDSN0NOi3tpwgHsQExjWRoKUGtjCkJ2gZRaaRtzhYLboMytOI9pj9PU7yCgY37auqdd4OyLofZDbkeuZmPA==", path)
            for package_path, entry in lock["packages"].items():
                if package_path == "node_modules/ws" or package_path.endswith("/node_modules/ws"):
                    self.assertEqual(entry["version"], target, package_path)
        root_lock = json.loads((root / "package-lock.json").read_text())
        for workspace, section in (("apps/p2", "dependencies"), ("apps/p3", "dependencies"),
                                   ("apps/p4", "dependencies"), ("packages/chord", "devDependencies")):
            manifest = json.loads((root / workspace / "package.json").read_text())
            self.assertEqual(manifest[section]["ws"], target, workspace)
            self.assertEqual(root_lock["packages"][workspace][section]["ws"], target, workspace)

    def test_distinguishes_standalone_and_node_package(self):
        script = Path(__file__).with_name("audit.py")
        self.assertTrue(script.is_file(), "missing first-party static artifact auditor")
        spec = importlib.util.spec_from_file_location("pi_ws_audit", script)
        self.assertIsNotNone(spec)
        assert spec is not None and spec.loader is not None
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        report = module.audit(
            Path(os.environ["PI_WS_BINARY_ARCHIVE"]),
            Path(os.environ["PI_WS_NPM_ARCHIVE"]),
        )
        self.assertEqual(report["standalone"]["module_count"], 4)
        self.assertEqual(report["standalone"]["application_npm_ws_markers"], [])
        self.assertTrue(report["standalone"]["native_codex_constructor"])
        self.assertTrue(report["standalone"].get("sdk_ws_builtin_import", False))
        self.assertTrue(report["standalone"]["bun_compatibility_pong_cap"])
        self.assertEqual(len(report["node_package"]["unbounded_ws_bundles"]), 1)
        self.assertFalse(report["pi_executed"])
        self.assertEqual(report["provider_calls"], 0)


if __name__ == "__main__":
    unittest.main()
