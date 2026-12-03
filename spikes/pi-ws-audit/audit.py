"""Inspect two pinned Pi release archives as data, never as executable code.

Bun layouts: oven-sh/bun@38afee6c84fcf48c0edb2466aa4b27d287a59c30,
src/standalone_graph/StandaloneModuleGraph.rs (repr(C), 64-bit little endian).
This is a version-specific static observation, not an exploit test or sandbox admission.
"""
import argparse
import hashlib
import json
from pathlib import Path
import struct
import tarfile
from typing import Any


BINARY_SHA256 = "acb943e33e71fe6f4db786f869724d3f43fa20dccac5d6b6b7e0d7461831a2f0"
NPM_SHA256 = "32b0ba6dc151a4ca3ef46384e7a62835df5a785f74f81ba0cf11d7be2a5db6bc"


def audit(binary_archive: Path, npm_archive: Path) -> dict[str, Any]:
    for path, expected in ((binary_archive, BINARY_SHA256), (npm_archive, NPM_SHA256)):
        with path.open("rb") as stream:
            actual = hashlib.file_digest(stream, "sha256").hexdigest()
        if actual != expected:
            raise ValueError("archive digest does not match the pinned release")
    with tarfile.open(binary_archive, "r:gz") as archive:
        member = archive.getmember("pi/pi")
        assert member.isfile() and member.size == 123492528
        stream = archive.extractfile(member)
        assert stream is not None
        elf = stream.read(member.size + 1)
        assert len(elf) == member.size
    assert elf[:6] == b"\x7fELF\x02\x01"
    assert struct.unpack_from("<H", elf, 18)[0] == 62
    shoff = struct.unpack_from("<Q", elf, 40)[0]
    shsize, shcount, names_index = struct.unpack_from("<HHH", elf, 58)
    assert shsize == 64 and 0 < names_index < shcount <= 64
    assert shoff + shcount * shsize <= len(elf)
    headers = [struct.unpack_from("<IIQQQQIIQQ", elf, shoff + i * shsize) for i in range(shcount)]
    names_header = headers[names_index]
    names = elf[names_header[4]:names_header[4] + names_header[5]]
    sections = {}
    for header in headers:
        name = names[header[0]:].split(b"\0", 1)[0].decode("ascii")
        if name in (".bun", ".bun_builtins"):
            assert name not in sections and header[4] + header[5] <= len(elf)
            sections[name] = (header[4], elf[header[4]:header[4] + header[5]])
    section_offset, section = sections[".bun"]
    graph_size = struct.unpack_from("<Q", section)[0]
    graph = section[8:]
    assert graph_size == len(graph) and graph.endswith(b"\n---- Bun! ----\n")
    trailer_size = len(b"\n---- Bun! ----\n")
    byte_count, table_at, table_size, entry_id, argv_at, argv_size, flags = struct.unpack_from(
        "<QIIIIII", graph, len(graph) - trailer_size - 32
    )
    assert byte_count == len(graph) - trailer_size - 32
    assert table_size % 52 == 0 and table_at + table_size <= byte_count
    assert argv_at + argv_size <= byte_count
    modules = []
    markers = []
    signatures = (b"_autoPong", b"receiverOnPing", b"node_modules/ws", b"maxPendingAutoPongs")
    application_sources = []
    for index in range(table_size // 52):
        record = struct.unpack_from("<12I4B", graph, table_at + index * 52)
        for pointer in range(0, 12, 2):
            assert record[pointer] + record[pointer + 1] <= byte_count
        name_at, name_size, data_at, data_size = record[:4]
        name = graph[name_at:name_at + name_size].decode("utf-8")
        content = graph[data_at:data_at + data_size]
        encoding, loader, module_format, side = record[12:]
        modules.append({
            "name": name, "size": data_size,
            "sha256": hashlib.sha256(content).hexdigest(),
            "bytecode_bytes": record[7], "module_info_bytes": record[9],
            "encoding": encoding, "loader": loader, "module_format": module_format, "side": side,
            "contents_offset_in_elf": section_offset + 8 + data_at,
        })
        if loader == 1:
            application_sources.append(content)
            for signature in signatures:
                if signature in content:
                    markers.append({"module": name, "marker": signature.decode("ascii")})
    assert 0 <= entry_id < len(modules)
    builtins_offset, builtins = sections[".bun_builtins"]
    native_constructor = any(
        b"const WebSocketWithProxy = class extends WebSocket" in content
        and b"process.versions?.bun" in content for content in application_sources
    )
    pong_cap = b"this._autoPong && nativeBufferedAmount(this) <= 16777216" in builtins
    unbounded = []
    with tarfile.open(npm_archive, "r:gz") as archive:
        for member in archive:
            if not member.isfile() or not member.name.endswith((".js", ".mjs", ".cjs")):
                continue
            assert member.size < 20_000_000
            stream = archive.extractfile(member)
            assert stream is not None
            content = stream.read(member.size + 1)
            assert len(content) == member.size
            signature = b"websocket._autoPong&&websocket.pong(data,!this._isServer,NOOP)"
            if signature in content:
                unbounded.append({
                    "name": member.name, "size": member.size,
                    "sha256": hashlib.sha256(content).hexdigest(),
                    "unbounded_receiver_signature": True,
                    "pending_pong_guard_symbol_present": b"_pendingAutoPongs" in content,
                })
    return {
        "advisory": "GHSA-37g9-w4hg-h9qr", "pi_version": "1.8.0",
        "method": "pinned-archive static inspection; no untrusted code execution",
        "standalone": {
            "archive_sha256": BINARY_SHA256, "elf_sha256": hashlib.sha256(elf).hexdigest(),
            "module_count": len(modules), "entry_id": entry_id, "graph_flags": flags,
            "modules": modules, "application_npm_ws_markers": markers,
            "native_codex_constructor": native_constructor,
            "sdk_ws_builtin_import": any(b'import * as NodeWs from "ws";' in content for content in application_sources),
            "bun_compatibility_pong_cap": pong_cap, "bun_builtins_offset": builtins_offset,
            "builtin_bytecode_flag_present": bool(flags & (1 << 6)),
            "scope": "embedded program only; not arbitrary extensions, other assets, or a general Bun security audit",
        },
        "node_package": {"archive_sha256": NPM_SHA256, "unbounded_ws_bundles": unbounded,
                         "stock_pi_exploit_reachability": "Not yet proven"},
        "pi_executed": False, "provider_calls": 0, "owner_hold_lifted": False,
        "e2_complete": False,
    }


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary_archive", type=Path)
    parser.add_argument("npm_archive", type=Path)
    args = parser.parse_args()
    print(json.dumps(audit(args.binary_archive, args.npm_archive), indent=2, sort_keys=True))
