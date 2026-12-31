"""Small synthetic programs and archives for the packaging tests."""

import gzip
import io
import struct
import tarfile

import distribution

MAC, INTEL, ARM = distribution.TARGETS


def macho(cpu=0x0100000C, dylib="/usr/lib/libSystem.B.dylib", tail=b""):
    name = dylib.encode() + b"\0"
    name += b"\0" * (-len(name) % 8)
    load = struct.pack("<IIIIII", 0xC, 24 + len(name), 24, 0, 0, 0) + name
    return struct.pack("<IIIIIIII", 0xFEEDFACF, cpu, 0, 2, 1, len(load), 0, 0) + load + tail


def elf(machine=62, interpreter=False, needed=False, tail=b""):
    count = 1 + interpreter + needed
    dynamic = 64 + 56 * count
    headers = struct.pack("<IIQQQQQQ", 1, 5, 0, 0, 0, 1, 1, 1)
    if interpreter:
        headers += struct.pack("<IIQQQQQQ", 3, 4, 0, 0, 0, 1, 1, 1)
    if needed:
        headers += struct.pack("<IIQQQQQQ", 2, 6, dynamic, 0, 0, 32, 32, 8)
    start = b"\x7fELF\x02\x01\x01" + b"\0" * 9
    start += struct.pack("<HHIQQQIHHHHHH", 2, machine, 1, 0, 64, 0, 0, 64, 56, count, 0, 0, 0)
    entries = struct.pack("<QQQQ", 1, 1, 0, 0) if needed else b""
    return start + headers + entries + tail


def program(target, **kwargs):
    return macho(**kwargs) if target == MAC else elf(183 if target == ARM else 62, **kwargs)


def files(binary):
    return {
        "bin/trk": binary,
        "share/man/man1/trk.1": b".TH TRK 1\n",
        "share/man/man1/trk-next.1": b".TH TRK-NEXT 1\n",
        "share/doc/trk/README.md": b"usage\n",
        "share/doc/trk/LICENSE": b"MIT License\n",
        "share/doc/trk/THIRD_PARTY_NOTICES.txt": b"notices\n",
    }


def archive(target=MAC, binary=None, source="unknown", package_revision=1, **changed):
    content = files(binary or program(target)) | changed
    return distribution.assemble(target, "0.0.0", content, source, package_revision)


def release(folder, targets=(MAC, INTEL, ARM), **kwargs):
    made = dict(archive(target, **kwargs) for target in targets)
    for name, data in made.items():
        (folder / name).write_bytes(data)
    (folder / "SHA256SUMS").write_text("".join(f"{distribution.sha(data)}  {name}\n" for name, data in sorted(made.items())))
    return folder


def members(data):
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
        return [(member, tar.extractfile(member).read()) for member in tar]


def repack(entries):
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for info, content in entries:
            info.size = len(content) if info.isreg() else 0
            tar.addfile(info, io.BytesIO(content))
    return gzip.compress(raw.getvalue(), mtime=0)
