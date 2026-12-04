"""Bounded data-only report import. Never use tarfile.extract(all)."""
import io
from pathlib import Path, PurePosixPath
import tarfile

MAX_ARCHIVE = 64 * 1024**2
MAX_FILE = 16 * 1024**2
MAX_ENTRIES = 8192


def export_reports(raw, destination):
    if len(raw) > MAX_ARCHIVE or destination.exists():
        raise ValueError("report size or destination refused")
    files = {}
    names = set()
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as archive:
        for i, member in enumerate(archive):
            name = member.name.removeprefix("./").rstrip("/")
            path = PurePosixPath(name)
            if (i >= MAX_ENTRIES or not name or len(name) > 512 or "\\" in name
                    or path.is_absolute() or ".." in path.parts or path.parts[0] != "output"
                    or name in names):
                raise ValueError("unsafe or duplicate report path")
            names.add(name)
            if member.isdir():
                continue
            if (not member.isfile() or member.issparse() or member.size < 0 or member.size > MAX_FILE
                    or len(path.parts) < 2 or path.suffix not in {".json", ".log", ".txt", ".diff"}):
                raise ValueError("report member refused")
            with archive.extractfile(member) as stream:
                content = stream.read(MAX_FILE + 1)
            if len(content) != member.size:
                raise ValueError("truncated report")
            files[Path(*path.parts[1:])] = content
    if not files:
        raise ValueError("empty report")
    # All headers and sizes are checked before writing; the destination is fresh.
    destination.mkdir(mode=0o700)
    for relative, content in files.items():
        target = destination / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        with target.open("xb") as stream:
            stream.write(content)
    return sorted(str(p) for p in files)
