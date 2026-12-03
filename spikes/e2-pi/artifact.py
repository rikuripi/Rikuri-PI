"""Read verified upstream release data; never execute or install it here."""
import hashlib
from pathlib import Path, PurePosixPath
import tarfile
from urllib.parse import urlsplit
from urllib.request import HTTPRedirectHandler, Request, build_opener

URL = "https://github.com/earendil-works/pi/releases/download/v1.8.0/pi-linux-x64.tar.gz"
SHA256 = "acb943e33e71fe6f4db786f869724d3f43fa20dccac5d6b6b7e0d7461831a2f0"
SIZE = 59026468
HOSTS = {"github.com", "release-assets.githubusercontent.com"}


def check_url(url: str) -> None:
    parsed = urlsplit(url)
    if parsed.scheme != "https" or parsed.hostname not in HOSTS or parsed.username or parsed.password or parsed.port not in (None, 443):
        raise ValueError("artifact destination not authorized")


class ReleaseRedirect(HTTPRedirectHandler):
    def redirect_request(self, req, fp, code, msg, headers, newurl):
        check_url(newurl)
        return super().redirect_request(req, fp, code, msg, headers, newurl)


def download(target: Path) -> None:
    check_url(URL)
    opener = build_opener(ReleaseRedirect())
    digest = hashlib.sha256()
    count = 0
    with opener.open(Request(URL, headers={"User-Agent": "Rikuri E2 pinned artifact"}), timeout=30) as response, target.open("xb") as output:
        while chunk := response.read(1024 * 1024):
            count += len(chunk)
            if count > SIZE:
                raise ValueError("artifact exceeds pinned size")
            digest.update(chunk)
            output.write(chunk)
    if count != SIZE or digest.hexdigest() != SHA256:
        raise ValueError("artifact identity mismatch")


def inspect_archive(path: Path, digest: str) -> list[str]:
    if path.stat().st_size > 64 * 1024 * 1024 or hashlib.sha256(path.read_bytes()).hexdigest() != digest:
        raise ValueError("archive checksum or size mismatch")
    names = []
    total = 0
    try:
        with tarfile.open(path, "r:gz") as archive:
            for member in archive:
                name = member.name
                relative = PurePosixPath(name)
                if (relative.is_absolute() or not relative.parts or relative.parts[0] != "pi"
                        or ".." in relative.parts or name != str(relative)
                        or any(ord(char) < 32 for char in name)
                        or not (member.isdir() or member.isfile()) or name in names):
                    raise ValueError("unsafe archive entry")
                total += member.size
                if len(names) >= 512 or total > 256 * 1024 * 1024:
                    raise ValueError("expanded artifact exceeds limit")
                names.append(name)
            if "pi/pi" not in names:
                raise ValueError("missing Pi executable")
            executable = archive.extractfile("pi/pi")
            if executable is None:
                raise ValueError("missing executable data")
            header = executable.read(20)
            if header[:6] != b"\x7fELF\x02\x01" or header[18:20] != b"\x3e\0":
                raise ValueError("not an amd64 ELF artifact")
    except (tarfile.TarError, OSError) as error:
        raise ValueError("invalid archive") from error
    return names


def extract_archive(path: Path, destination: Path, digest: str) -> None:
    inspect_archive(path, digest)  # Validate every member before creating output.
    destination.mkdir(mode=0o700)  # Must be a fresh task-owned directory.
    with tarfile.open(path, "r:gz") as archive:
        for member in archive:
            target = destination / member.name
            if member.isdir():
                target.mkdir(parents=True, exist_ok=True, mode=0o755)
                continue
            target.parent.mkdir(parents=True, exist_ok=True, mode=0o755)
            stream = archive.extractfile(member)
            if stream is None:
                raise ValueError("missing archive member")
            with target.open("xb") as output:
                remaining = member.size
                while remaining:
                    chunk = stream.read(min(remaining, 1024 * 1024))
                    if not chunk:
                        raise ValueError("truncated archive member")
                    output.write(chunk)
                    remaining -= len(chunk)
            target.chmod(0o555 if member.name == "pi/pi" else 0o444)
