"""First-party lifecycle failures; Docker unavailable here is mocked explicitly."""
import contextlib
import io
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import Mock, patch
sys.path.insert(0, str(Path(__file__).resolve().parent))


class CleanupTests(unittest.TestCase):
    def test_lost_execution_grant_delivery_cannot_claim_tool_never_started(self):
        import controller
        attached = Mock()
        attached.stdin.write.side_effect = BrokenPipeError('synthetic delivery failure')
        receipt = {'tool_started': False}
        with self.assertRaises(BrokenPipeError):
            controller.grant_execution(attached, '123:1', receipt)
        self.assertIsNone(receipt['tool_started'])
        self.assertIs(receipt['execution_grant_attempted'], True)

    def test_reports_and_all_wire_closes_survive_container_cleanup_failure(self):
        import controller
        import report_transport
        attached = Mock()
        attached.stdin.close.side_effect = BrokenPipeError('synthetic close failure')
        receipt = {'cleanup_verified': False}
        output = io.StringIO()
        with contextlib.redirect_stdout(output), patch.object(controller, 'run', side_effect=RuntimeError('synthetic Docker failure')):
            with self.assertRaises(RuntimeError):
                controller.finalize('a' * 64, attached, receipt, b'synthetic report')
        self.assertEqual(report_transport.decode(output.getvalue()), b'synthetic report')
        for stream in (attached.stdin, attached.stdout, attached.stderr): stream.close.assert_called_once()
        self.assertIs(receipt['cleanup_verified'], False)

    def test_successful_owned_removal_is_read_back_before_claiming_cleanup(self):
        import controller
        attached = Mock(); receipt = {'cleanup_verified': False}
        missing = subprocess.CompletedProcess([], 1, b'', b'Error: No such object: ' + b'a'*64)
        with patch.object(controller, 'run') as command, patch.object(controller.subprocess, 'run', return_value=missing) as read_back:
            controller.finalize('a'*64, attached, receipt, None)
        self.assertEqual(command.call_args.args[0], ['docker', 'rm', '--force', 'a'*64])
        read_back.assert_called_once()
        self.assertIs(receipt['cleanup_verified'], True)


if __name__ == '__main__': unittest.main()
