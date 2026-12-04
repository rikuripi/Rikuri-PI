"""Data-only bounded native Actions-log report transport; no upload dependency."""
import base64
import gzip
import hashlib
import io
import json
from pathlib import Path
import sys
sys.path.insert(0, str(Path(__file__).resolve().parent))
from artifacts import MAX_ARCHIVE, export_reports
from protocol import loads


def encode(raw):
    if len(raw) > MAX_ARCHIVE:
        raise ValueError('archive budget exceeded')
    packed = gzip.compress(raw, compresslevel=6, mtime=0)
    yield 'MUTATION_ARCHIVE_HEADER=' + json.dumps({'schema': 1, 'sha256': hashlib.sha256(raw).hexdigest(), 'bytes': len(raw), 'gzip_bytes': len(packed)})
    encoded = base64.b64encode(packed).decode()
    for at in range(0, len(encoded), 3000):
        yield 'MUTATION_ARCHIVE_CHUNK=' + encoded[at:at + 3000]
    yield 'MUTATION_ARCHIVE_END'


def decode(text):
    if len(text) > 128 * 1024**2:
        raise ValueError('log budget exceeded')
    header = None; chunks = []; complete = False; size = 0
    for line in text.splitlines():
        if 'MUTATION_ARCHIVE_HEADER=' in line:
            if header is not None or complete:
                raise ValueError('duplicate archive frame')
            header = loads(line.split('MUTATION_ARCHIVE_HEADER=', 1)[1])
            if (header.get('schema') != 1 or type(header.get('bytes')) is not int
                    or not 0 < header['bytes'] <= MAX_ARCHIVE or type(header.get('gzip_bytes')) is not int
                    or not 0 < header['gzip_bytes'] <= MAX_ARCHIVE + 1024**2):
                raise ValueError('archive header refused')
        elif 'MUTATION_ARCHIVE_CHUNK=' in line:
            if header is None or complete:
                raise ValueError('unbound archive chunk')
            chunk = line.split('MUTATION_ARCHIVE_CHUNK=', 1)[1].strip()
            size += len(chunk)
            if size > 90 * 1024**2 or len(chunk) > 3000:
                raise ValueError('encoded archive budget exceeded')
            chunks.append(chunk)
        elif 'MUTATION_ARCHIVE_END' in line:
            if header is None or complete:
                raise ValueError('invalid archive end')
            complete = True
    if header is None or not complete:
        raise ValueError('incomplete report frame')
    packed = base64.b64decode(''.join(chunks), validate=True)
    if len(packed) != header['gzip_bytes']:
        raise ValueError('compressed byte count mismatch')
    with gzip.GzipFile(fileobj=io.BytesIO(packed), mode='rb') as stream:
        raw = stream.read(MAX_ARCHIVE + 1)
    if len(raw) != header['bytes'] or hashlib.sha256(raw).hexdigest() != header.get('sha256'):
        raise ValueError('report size/hash mismatch')
    return raw


if __name__ == '__main__':
    if len(sys.argv) != 3:
        raise SystemExit('usage: report_transport.py JOB-LOG FRESH-OUTPUT-DIRECTORY')
    export_reports(decode(Path(sys.argv[1]).read_text()), Path(sys.argv[2]))
