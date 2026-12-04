"""Synthetic archive fixtures, never executable software."""
import io
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))


def archive(name="output/worker.json", link=None):
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w") as t:
        m = tarfile.TarInfo(name)
        if link:
            m.type = tarfile.SYMTYPE
            m.linkname = link
            t.addfile(m)
        else:
            m.size = 2
            t.addfile(m, io.BytesIO(b"{}"))
    return raw.getvalue()


class ArchiveTests(unittest.TestCase):
    def test_pinned_log_directory_cannot_silently_skip_resource_errors(self):
        import controller
        from test_protocol import outcome_fixture
        result, _ = outcome_fixture()
        with tempfile.TemporaryDirectory() as td:
            out = Path(td); (out / 'log').mkdir()
            (out / 'log/baseline.log').write_text('baseline succeeded')
            (out / 'log/mutant.log').write_text('No space left on device (os error 28)')
            with self.assertRaisesRegex(ValueError, 'resource failure'):
                controller.validate_scenario_logs(out, result)
            (out / 'log/mutant.log').write_text('test caught the mutant')
            controller.validate_scenario_logs(out, result)
            (out / 'log/mutant.log').unlink()
            with self.assertRaisesRegex(ValueError, 'missing declared'):
                controller.validate_scenario_logs(out, result)

    def test_sparse_report_cannot_expand_beyond_the_raw_archive_budget(self):
        import artifacts
        raw = io.BytesIO()
        with tarfile.open(fileobj=raw, mode='w', format=tarfile.PAX_FORMAT) as t:
            m = tarfile.TarInfo('output/sparse.log'); m.size = 1
            m.pax_headers = {'GNU.sparse.map': '0,1', 'GNU.sparse.size': '1048576'}
            t.addfile(m, io.BytesIO(b'x'))
        with tempfile.TemporaryDirectory() as td, self.assertRaises(ValueError):
            artifacts.export_reports(raw.getvalue(), Path(td) / 'reports')

    def test_safe_report_is_extracted_without_preserving_foreign_permissions(self):
        import artifacts
        with tempfile.TemporaryDirectory() as td:
            artifacts.export_reports(archive(), Path(td) / "reports")
            self.assertEqual((Path(td) / "reports/worker.json").read_text(), "{}")


    def test_characterize_links_traversal_wrong_root_and_oversized_reports_refused(self):
        import artifacts
        for raw in [archive(link='/host-file'), archive('../escape.json'), archive('/absolute.json'), archive('other/file.json')]:
            with tempfile.TemporaryDirectory() as td, self.assertRaises(ValueError):
                artifacts.export_reports(raw, Path(td) / 'reports')
            self.assertFalse((Path(td) / 'reports').exists())

    def test_characterize_source_data_parser_and_tool_identity_refusals(self):
        import controller
        raw=io.BytesIO()
        with tarfile.open(fileobj=raw,mode='w') as t:
            m=tarfile.TarInfo('Cargo.toml');m.size=2;t.addfile(m,io.BytesIO(b'{}'))
        with tempfile.TemporaryDirectory() as td:
            result=controller.unpack_source(raw.getvalue(),Path(td)/'source')
            self.assertIn('Cargo.toml',result)
        with self.assertRaises(ValueError): controller.tool_bytes(b'not the reviewed archive')

if __name__ == "__main__":
    unittest.main()
