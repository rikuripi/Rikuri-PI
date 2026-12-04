"""First-party preparation tests; fixtures are not mutation evidence."""
import copy
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))


class ContextTests(unittest.TestCase):
    def test_capacity_refuses_private_small_or_memory_pressured_hosts(self):
        import protocol
        protocol.validate_capacity(16 * 1024**3, 14 * 1024**3, 4, True)
        for args in [(8 * 1024**3, 7 * 1024**3, 2, True), (16 * 1024**3, 9 * 1024**3, 4, True), (16 * 1024**3, 14 * 1024**3, 4, False)]:
            with self.subTest(args=args), self.assertRaises(ValueError): protocol.validate_capacity(*args)

    def test_exact_merged_pr_identity_is_required(self):
        import protocol
        pr = {'state': 'MERGED', 'isDraft': False, 'headRefOid': protocol.TARGET,
              'baseRefOid': protocol.BASE, 'baseRefName': 'main',
              'mergeCommit': {'oid': '13fc89e5bd6a3a9acbdc4c5448ee65d442e63699'}}
        protocol.validate_pr(pr)
        for key, value in [('state', 'OPEN'), ('isDraft', True), ('headRefOid', '0'*40), ('baseRefOid', '0'*40), ('mergeCommit', {'oid': '0'*40})]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                protocol.validate_pr({**pr, key: value})

    def test_ordinary_host_refuses_before_any_external_operation(self):
        import protocol
        with self.assertRaisesRegex(ValueError, "host context"):
            protocol.approved_context({})


def outcome_fixture():
    # Source-derived v27.1 fixture: to_json adds diff; Serialize does not.
    # This is not captured tool output or an actual mutation-run receipt.
    mutant = {"name": "synthetic predicate", "package": "rikurid", "file": "apps/rikurid/src/e2_fixture.rs",
              "function": None, "span": {"start": {"line": 1, "column": 1}, "end": {"line": 1, "column": 4}},
              "replacement": "false", "genre": "FnValue"}
    baseline = {"scenario": "Baseline", "summary": "Success", "log_path": "log/baseline.log", "diff_path": None,
                "phase_results": [{"phase": "Test", "process_status": "Success"}]}
    caught = {"scenario": {"Mutant": mutant}, "summary": "CaughtMutant", "log_path": "log/mutant.log", "diff_path": "diff/mutant.diff",
              "phase_results": [{"phase": "Test", "process_status": {"Failure": 101}}]}
    return {"outcomes": [baseline, caught], "total_mutants": 1, "caught": 1, "missed": 0, "timeout": 0,
            "unviable": 0, "success": 0, "start_time": "2026-12-04T00:00:00Z", "end_time": "2026-12-04T00:00:01Z", "cargo_mutants_version": "27.1.0"}, [{**mutant, "diff": "--- a/fixture.rs\n+++ b/fixture.rs\n@@ -1 +1 @@\n-true\n+false\n"}]


class OutcomeTests(unittest.TestCase):
    def test_listing_diff_metadata_cannot_mask_a_different_mutant_identity(self):
        import protocol
        report, mutants = outcome_fixture()
        report['outcomes'][1]['scenario']['Mutant']['replacement'] = 'different-literal'
        with self.assertRaisesRegex(ValueError, 'missing or duplicate'):
            protocol.validate_outcomes(report, mutants, 0, {'apps/rikurid/src/e2_fixture.rs'})

    def test_duplicate_and_nonfinite_json_cannot_manufacture_evidence(self):
        import protocol
        for raw in ['{"caught":1,"caught":0}', '{"caught":NaN}', '{"caught":Infinity}']:
            with self.subTest(raw=raw), self.assertRaises(ValueError): protocol.loads(raw)
        self.assertEqual(protocol.loads('{"caught":1}'), {'caught': 1})

    def test_resource_limits_cannot_turn_exhaustion_into_a_caught_mutant(self):
        import protocol
        good = {'memory_events': 'oom 0\noom_kill 0\n', 'pids_events': 'max 0\n',
                'memory_peak': '123456', 'work_free_after': 512 * 1024**2}
        protocol.validate_resources(good)
        for key, value in [('memory_events', 'oom 1\noom_kill 1\n'), ('pids_events', 'max 1\n'),
                           ('work_free_after', 0), ('memory_peak', str(protocol.MEMORY + 1))]:
            with self.subTest(key=key), self.assertRaises(ValueError):
                protocol.validate_resources({**good, key: value})

    def test_complete_caught_fixture_is_evidence_not_approval(self):
        import protocol
        result, mutants = outcome_fixture()
        parsed = protocol.validate_outcomes(result, mutants, 0, {"apps/rikurid/src/e2_fixture.rs"})
        self.assertEqual(parsed["caught"], 1)
        self.assertIs(parsed["automatic_approval"], False)


    def test_non_timestamp_completion_is_refused(self):
        import protocol
        result, mutants = outcome_fixture()
        result['end_time'] = True
        with self.assertRaises(ValueError):
            protocol.validate_outcomes(result, mutants, 0, {'apps/rikurid/src/e2_fixture.rs'})

    def test_characterize_incomplete_inconsistent_and_out_of_scope_evidence_refusals(self):
        import protocol
        for field, value in [('caught', True), ('total_mutants', 0), ('cargo_mutants_version', 'other'), ('end_time', None)]:
            with self.subTest(field=field):
                report, mutants = outcome_fixture(); report[field] = value
                with self.assertRaises(ValueError):
                    protocol.validate_outcomes(report, mutants, 0, {'apps/rikurid/src/e2_fixture.rs'})
        for change in ['no-baseline', 'missing-mutant', 'duplicate-mutant', 'no-phase', 'not-a-test-failure', 'unknown-outcome']:
            with self.subTest(change=change):
                report, mutants = outcome_fixture()
                if change == 'no-baseline': report['outcomes'].pop(0)
                elif change == 'missing-mutant': report['outcomes'].pop()
                elif change == 'duplicate-mutant': report['outcomes'].append(copy.deepcopy(report['outcomes'][1]))
                elif change == 'no-phase': report['outcomes'][1]['phase_results'] = []
                elif change == 'not-a-test-failure': report['outcomes'][1]['phase_results'][0]['process_status'] = 'Success'
                else: report['outcomes'][1]['summary'] = 'Success'
                with self.assertRaises(ValueError):
                    protocol.validate_outcomes(report, mutants, 0, {'apps/rikurid/src/e2_fixture.rs'})
        report, mutants = outcome_fixture()
        with self.assertRaises(ValueError): protocol.validate_outcomes(report, mutants, 0, {'another.rs'})
        with self.assertRaises(ValueError): protocol.validate_outcomes(report, mutants, 2, {'apps/rikurid/src/e2_fixture.rs'})

    def test_characterize_survivor_timeout_and_unviable_counts_are_not_hidden(self):
        import protocol
        for label, counter, phase, status, code in [('MissedMutant', 'missed', 'Test', 'Success', 2), ('Timeout', 'timeout', 'Test', 'Timeout', 3), ('Unviable', 'unviable', 'Build', {'Failure': 101}, 0)]:
            with self.subTest(label=label):
                report, mutants = outcome_fixture()
                report['caught'] = 0; report[counter] = 1
                report['outcomes'][1]['summary'] = label
                report['outcomes'][1]['phase_results'] = [{'phase': phase, 'process_status': status}]
                result = protocol.validate_outcomes(report, mutants, code, {'apps/rikurid/src/e2_fixture.rs'})
                self.assertEqual(result[counter], 1)
                self.assertIs(result['automatic_approval'], False)
                if counter == 'unviable': self.assertIs(result['usable_for_review'], False)


if __name__ == "__main__":
    unittest.main()
