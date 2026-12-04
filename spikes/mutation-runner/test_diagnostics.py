"""First-party, source-derived failures over real local pipes; no Docker/tool run."""
import json
import os
from pathlib import Path
from types import SimpleNamespace
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))


def wire_record(value):
    """OS pipes exercise the real reader without a foreign process or fake API."""
    out_r, out_w = os.pipe()
    err_r, err_w = os.pipe()
    os.write(out_w, (json.dumps(value) + '\n').encode())
    os.close(out_w)
    return SimpleNamespace(stdout=os.fdopen(out_r, 'rb'), stderr=os.fdopen(err_r, 'rb')), err_w


class CompletionDiagnosticsTests(unittest.TestCase):
    def test_characterize_reported_spawn_is_not_verified_tool_execution(self):
        import controller
        import worker
        record = worker.failure_record(RuntimeError('synthetic result-collection failure'), 'collect_result', True, '123:1')
        wire, err_w = wire_record(record)
        receipt = {'tool_started': None, 'automatic_approval': False}
        try:
            with self.assertRaises(ValueError): controller.read_completion(wire, 1, '123:1', receipt)
        finally:
            wire.stdout.close(); wire.stderr.close(); os.close(err_w)
        self.assertIs(receipt['worker_response']['reported_tool_executed'], True)
        self.assertIsNone(receipt['tool_started'])
        self.assertNotIn('mutation', receipt)
        self.assertIs(receipt['automatic_approval'], False)

    def test_mismatched_finished_context_is_named_without_echoing_untrusted_identity(self):
        import controller
        record = {'phase': 'finished', 'task': 'synthetic-private-identity', 'run_id': '123:1', 'tool_exit_code': 0}
        wire, err_w = wire_record(record)
        receipt = {'tool_started': None, 'automatic_approval': False}
        try:
            with self.assertRaises(ValueError): controller.read_completion(wire, 1, '123:1', receipt)
        finally:
            wire.stdout.close(); wire.stderr.close(); os.close(err_w)
        response = receipt['worker_response']
        self.assertEqual(response['reported_phase'], 'finished')
        self.assertIs(response['task_matches'], False)
        self.assertIs(response['run_id_matches'], True)
        self.assertNotIn('synthetic-private-identity', json.dumps(receipt))
        self.assertIsNone(receipt['tool_started'])

    def test_bound_worker_refusal_preserves_context_without_completing_or_promoting_start(self):
        import controller
        import worker
        record = worker.failure_record(PermissionError(13, 'synthetic read refusal'), 'copy_seed', False, '123:1')
        wire, err_w = wire_record(record)
        receipt = {'tool_started': None, 'automatic_approval': False, 'status': 'REFUSED'}
        try:
            with self.assertRaisesRegex(ValueError, 'missing bound completion record'):
                controller.read_completion(wire, 1, '123:1', receipt)
        finally:
            wire.stdout.close(); wire.stderr.close(); os.close(err_w)
        response = receipt['worker_response']
        self.assertEqual(response['classification'], 'bound_refusal')
        self.assertIs(response['bound'], True)
        self.assertEqual(response['stage'], 'copy_seed')
        self.assertEqual(response['error_type'], 'PermissionError')
        self.assertEqual(response['errno'], 13)
        self.assertEqual(response['reason'], record['reason'])
        self.assertIs(response['reported_tool_executed'], False)
        self.assertIsNone(receipt['tool_started'])
        self.assertIs(receipt['automatic_approval'], False)
        self.assertEqual(receipt['status'], 'REFUSED')

    def test_legacy_refusal_reason_survives_the_actual_completion_reader(self):
        import controller
        # Shape from the old worker's exception handler, NOT recovered run output.
        record = {'status': 'REFUSED', 'tool_executed': False,
                  'reason': 'synthetic filesystem failure before tool spawn'}
        wire, err_w = wire_record(record)
        receipt = {'tool_started': None, 'automatic_approval': False}
        try:
            with self.assertRaisesRegex(ValueError, 'missing bound completion record'):
                controller.read_completion(wire, 1, '123:1', receipt)
        finally:
            wire.stdout.close(); wire.stderr.close(); os.close(err_w)
        self.assertIn('worker_response', receipt, 'the decoded worker refusal was discarded')
        self.assertEqual(receipt['worker_response']['reason'], record['reason'])
        self.assertEqual(receipt['worker_response']['classification'], 'legacy_unbound_refusal')
        self.assertIs(receipt['worker_response']['bound'], False)
        self.assertIsNone(receipt['tool_started'])
        self.assertIs(receipt['automatic_approval'], False)


    def test_characterize_finished_record_stays_unchanged_and_start_unknown(self):
        import controller
        record = {'phase': 'finished', 'task': controller.p.TASK, 'run_id': '123:1', 'tool_exit_code': 0}
        wire, err_w = wire_record(record)
        receipt = {'tool_started': None, 'automatic_approval': False}
        try:
            self.assertEqual(controller.read_completion(wire, 1, '123:1', receipt), record)
        finally:
            wire.stdout.close(); wire.stderr.close(); os.close(err_w)
        self.assertEqual(receipt, {'tool_started': None, 'automatic_approval': False})

    def test_characterize_untrusted_or_mismatched_diagnostics_cannot_gain_authority(self):
        import controller
        import worker
        good = worker.failure_record(RuntimeError('synthetic bounded detail'), 'copy_seed', False, '123:1')
        cases = [('task', 'other-task'), ('run_id', '999:1'), ('schema', True),
                 ('stage', 'not-an-operation'), ('tool_executed', 1), ('errno', True),
                 ('reason', 'x' * 301), ('error_type', 'x' * 81),
                 ('environment', {'TOKEN': 'synthetic-private-marker'}), ('automatic_approval', True)]
        for key, value in cases:
            with self.subTest(key=key):
                wire, err_w = wire_record({**good, key: value})
                receipt = {'tool_started': None, 'automatic_approval': False}
                try:
                    with self.assertRaises(ValueError): controller.read_completion(wire, 1, '123:1', receipt)
                finally:
                    wire.stdout.close(); wire.stderr.close(); os.close(err_w)
                response = receipt['worker_response']
                self.assertIs(response['bound'], False)
                self.assertEqual(response['classification'], 'unexpected_record')
                self.assertNotIn('reason', response)
                self.assertNotIn('synthetic-private-marker', json.dumps(receipt))
                self.assertIsNone(receipt['tool_started'])
                self.assertIs(receipt['automatic_approval'], False)

class WorkerDiagnosticsTests(unittest.TestCase):
    def test_characterize_workspace_success_copies_only_test_data_without_spawning(self):
        import tempfile
        import worker
        from unittest.mock import patch
        with tempfile.TemporaryDirectory() as td:
            root = Path(td); source = root / 'source'; seed = root / 'seed'; work = root / 'work'
            for path in (source, seed, work): path.mkdir()
            (source / 'file.txt').write_text('synthetic source')
            (seed / 'file.txt').write_text('synthetic cache')
            state = {'stage': 'entry'}
            with patch.object(worker.subprocess, 'Popen', side_effect=AssertionError('must not spawn')):
                output = worker.prepare_workspace(source, seed, work, state)
            self.assertEqual(output, work / 'output')
            self.assertTrue(output.is_dir())
            self.assertEqual((work / 'repo/file.txt').read_text(), 'synthetic source')
            self.assertEqual((work / 'cargo/file.txt').read_text(), 'synthetic cache')
            self.assertEqual(state['stage'], 'prepare_output')

    def test_characterize_real_main_exception_handler_emits_bound_stage_without_spawning(self):
        import contextlib
        import io
        from unittest.mock import patch
        import worker
        captured = io.StringIO()
        with patch.object(worker.sys, 'argv', ['worker.py']), patch.object(worker.os, 'environ', {'MUTATION_RUN_ID': '123:1'}), \
                patch.object(worker, 'run_checks', side_effect=PermissionError(13, 'synthetic admission refusal')), \
                patch.object(worker.subprocess, 'Popen', side_effect=AssertionError('must not spawn')) as spawn, \
                contextlib.redirect_stdout(captured):
            self.assertEqual(worker.main(), 1)
        record = json.loads(captured.getvalue())
        self.assertEqual(record['phase'], 'refused')
        self.assertEqual(record['stage'], 'parent_admission')
        self.assertEqual(record['run_id'], '123:1')
        self.assertEqual(record['error_type'], 'PermissionError')
        self.assertIs(record['tool_executed'], False)
        spawn.assert_not_called()

    def test_characterize_long_messages_remain_bounded_and_json_escaped(self):
        import worker
        record = worker.failure_record(RuntimeError('synthetic\n\x1b' + 'x' * 1000), 'copy_seed', True, '123:1')
        self.assertEqual(len(record['reason']), 300)
        self.assertIs(record['tool_executed'], True)
        encoded = json.dumps(record)
        self.assertNotIn('\x1b', encoded)
        self.assertEqual(json.loads(encoded), record)

    def test_real_workspace_failure_keeps_its_stage_and_bounded_exception(self):
        import tempfile
        import worker
        with tempfile.TemporaryDirectory() as td:
            root = Path(td); source = root / 'source'; seed = root / 'seed'; work = root / 'work'
            for path in (source, seed, work): path.mkdir()
            (source / 'Cargo.toml').write_text('synthetic first-party data')
            (seed / 'cache.txt').write_text('synthetic cache data')
            # Safe collision in this test's own directory; not the original run cause.
            (work / 'cargo').write_text('existing synthetic file')
            state = {'stage': 'entry'}
            with self.assertRaises(FileExistsError) as failed:
                worker.prepare_workspace(source, seed, work, state)
            record = worker.failure_record(failed.exception, state['stage'], False, '123:1')
        self.assertEqual(record['phase'], 'refused')
        self.assertEqual(record['task'], worker.p.TASK)
        self.assertEqual(record['run_id'], '123:1')
        self.assertEqual(record['stage'], 'copy_seed')
        self.assertEqual(record['error_type'], 'FileExistsError')
        self.assertEqual(record['errno'], 17)
        self.assertIs(record['tool_executed'], False)
        self.assertLessEqual(len(record['reason']), 300)


if __name__ == '__main__':
    unittest.main()
