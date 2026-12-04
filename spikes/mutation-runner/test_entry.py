"""Exercise real first-party entry points; no third-party execution."""
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest

ROOT = Path(__file__).resolve().parent


class EntryTests(unittest.TestCase):
    def test_report_export_requires_stopped_init_and_no_untrusted_descendants(self):
        sys.path.insert(0, str(ROOT))
        import worker
        worker.validate_snapshot('State:\tT (stopped)\n', '1\n42\n', 42)
        for status, pids in [('State:\tR (running)', '1 42'), ('State:\tT (stopped)', '1 42 43'), ('', '1 42')]:
            with self.subTest(status=status, pids=pids), self.assertRaises(ValueError):
                worker.validate_snapshot(status, pids, 42)

    def test_controller_refuses_ordinary_host_before_container_or_network_operations(self):
        process = subprocess.run([sys.executable, '-I', '-B', str(ROOT / 'controller.py'), '--run'],
                                 capture_output=True, text=True, timeout=5, env={'PATH': '/usr/bin:/bin'})
        self.assertEqual(process.returncode, 1, process.stderr)
        self.assertEqual(json.loads(process.stdout)['status'], 'REFUSED')
        self.assertIs(json.loads(process.stdout)['tool_started'], False)

    def test_worker_refuses_ordinary_host_without_file_or_network_grants(self):
        process = subprocess.run([sys.executable, '-I', '-B', str(ROOT / 'worker.py')],
                                 capture_output=True, text=True, timeout=5, env={'PATH': '/usr/bin:/bin'})
        self.assertEqual(process.returncode, 1, process.stderr)
        self.assertEqual(json.loads(process.stdout)['status'], 'REFUSED')
        self.assertIs(json.loads(process.stdout)['tool_executed'], False)


if __name__ == '__main__':
    unittest.main()
