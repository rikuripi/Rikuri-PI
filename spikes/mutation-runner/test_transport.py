"""Synthetic native-log transport fixtures, not hosted run evidence."""
import io
from pathlib import Path
import sys
import unittest
sys.path.insert(0, str(Path(__file__).resolve().parent))

class TransportTests(unittest.TestCase):
    def test_native_log_framing_round_trip_is_hash_checked(self):
        import report_transport as t
        raw = b'synthetic bounded report archive'
        text = '\n'.join('2026-12-04T00:00:00Z ' + line for line in t.encode(raw))
        self.assertEqual(t.decode(text), raw)

    def test_characterize_incomplete_duplicate_corrupt_and_unbound_frames_refused(self):
        import report_transport as t
        lines=list(t.encode(b'synthetic archive'))
        for text in ['\n'.join(lines[:-1]), '\n'.join(lines+lines), '\n'.join([lines[1]]), '\n'.join([lines[0].replace('synthetic','wrong')]+[lines[1].replace('A','B')]+lines[2:])]:
            # The last corruption may be a no-op if that base64 has no A; use an explicit header hash mutation below.
            if text == '\n'.join(lines): continue
            with self.assertRaises((ValueError, OSError, EOFError)): t.decode(text)
        bad=lines.copy();bad[0]=bad[0].replace('"sha256": "','"sha256": "wrong')
        with self.assertRaises(ValueError):t.decode('\n'.join(bad))

if __name__ == '__main__': unittest.main()
