"""Build and check trk archives and write the Homebrew formula for them (PK-02, PK-03)."""

import argparse
import getpass
import gzip
import hashlib
import io
import json
import os
from pathlib import Path
import platform
import re
import struct
import subprocess
import sys
import tarfile
import tomllib

import notices

ROOT = Path(__file__).resolve().parents[1]
sys.path.append(str(ROOT / "scripts"))
import manuals  # noqa: E402

MAC, INTEL, ARM = "aarch64-apple-darwin", "x86_64-unknown-linux-musl", "aarch64-unknown-linux-musl"
# The processor number in the header of the executable: CPU_TYPE_ARM64 for Mach-O, e_machine for ELF.
TARGETS = {MAC: 0x0100000C, INTEL: 62, ARM: 183}
BUILD = "share/doc/trk/BUILD.json"
PLACES = re.compile(r"bin/trk|share/man/man1/trk(-[a-z0-9-]+)?\.1|share/doc/trk/(README\.md|LICENSE|THIRD_PARTY_NOTICES\.txt|BUILD\.json)")
REQUIRED = {"bin/trk", "share/man/man1/trk.1", "share/doc/trk/README.md", "share/doc/trk/LICENSE", "share/doc/trk/THIRD_PARTY_NOTICES.txt", BUILD}
# Paths below somebody's home folder, on whatever machine the program was built.
# The public addresses of trk, which its texts name.
ADDRESSES = (b"mbackschat/trk", b"mbackschat/tap")
LOCAL_PATH = re.compile(rb"(?:/Users|/home)/[A-Za-z0-9._-]+/|/root/\.(?:cargo|rustup)/")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def cargo_version(root=ROOT):
    return tomllib.loads((root / "Cargo.toml").read_text())["package"]["version"]


def host_target():
    return {("Darwin", "arm64"): MAC, ("Linux", "x86_64"): INTEL, ("Linux", "aarch64"): ARM}.get((platform.system(), platform.machine()))


def check_target(target):
    if target not in TARGETS:
        raise ValueError(f"unsupported target {target}: trk is built for {', '.join(TARGETS)}")


def check_macho(data):
    magic, processor, _, kind, commands = struct.unpack_from("<IIIII", data)
    if (magic, processor, kind) != (0xFEEDFACF, TARGETS[MAC], 2):
        raise ValueError("not a Mach-O executable for arm64 alone")
    offset = 32
    for _ in range(commands):
        command, size = struct.unpack_from("<II", data, offset)
        if size < 8:
            raise ValueError("broken Mach-O executable")
        # A library of Homebrew or of the builder would be missing on the next machine.
        if command in (0xC, 0x80000018, 0x8000001F):
            name = data[offset + struct.unpack_from("<I", data, offset + 8)[0]:offset + size].split(b"\0")[0]
            if not name.startswith((b"/usr/lib/", b"/System/Library/")):
                raise ValueError(f"executable needs a library that macOS does not have: {name.decode(errors='replace')}")
        offset += size


def check_elf(data, target):
    kind, processor = struct.unpack_from("<HH", data, 16)
    if data[:6] != b"\x7fELF\x02\x01" or kind not in (2, 3) or processor != TARGETS[target]:
        raise ValueError(f"not a 64-bit ELF executable for {target}")
    start, = struct.unpack_from("<Q", data, 32)
    size, count = struct.unpack_from("<HH", data, 54)
    for index in range(count):
        segment, _, offset, _, _, length = struct.unpack_from("<IIQQQQ", data, start + index * size)
        if segment == 3:
            raise ValueError("executable is not static: it names a loader")
        # A static position-independent program has a dynamic section too, but needs no library.
        if segment == 2 and any(struct.unpack_from("<Q", data, at)[0] == 1 for at in range(offset, offset + length, 16)):
            raise ValueError("executable is not static: it needs a shared library")


def check_executable(data, target):
    try:
        check_macho(data) if target == MAC else check_elf(data, target)
    except struct.error:
        raise ValueError(f"cut off executable for {target}") from None


def personal():
    """Strings of the machine that runs this, which must not leave it."""
    found = subprocess.run(["git", "config", "--get", "user.email"], capture_output=True, text=True)
    values = {"home folder": str(Path.home()), "user name": getpass.getuser(), "git address": found.stdout.strip()}
    # Short names and root occur in ordinary text, and runner is everybody's name on the machines of GitHub.
    return {label: value.encode() for label, value in values.items() if len(value) >= 4 and value not in ("root", "runner")}


def pack(top, files, programs=frozenset({"bin/trk"})):
    raw = io.BytesIO()
    with tarfile.open(fileobj=raw, mode="w", format=tarfile.USTAR_FORMAT) as tar:
        for name in sorted(files):
            # Time, owner and group stay at zero, so that the same input gives the same bytes.
            info = tarfile.TarInfo(f"{top}/{name}")
            info.size, info.mode = len(files[name]), 0o755 if name in programs else 0o644
            tar.addfile(info, io.BytesIO(files[name]))
    return raw.getvalue()


def assemble(target, version, files, source_revision, package_revision=1):
    """Return the name and bytes of the archive. files maps paths in the archive to their content."""
    check_target(target)
    if not re.fullmatch(r"[0-9a-f]{40}|unknown", source_revision):
        raise ValueError("source revision must be a full commit hash or unknown")
    record = {"name": "trk", "version": version, "package_revision": package_revision, "target": target,
              "source_revision": source_revision, "binary_sha256": sha(files["bin/trk"]), "binary_bytes": len(files["bin/trk"]),
              "local_paths_in_binary": len(LOCAL_PATH.findall(files["bin/trk"])),
              "files": {name: sha(data) for name, data in sorted(files.items())}}
    top = f"trk-{version}-{target}"
    content = files | {BUILD: (json.dumps(record, indent=2) + "\n").encode()}
    return f"{top}.tar.gz", gzip.compress(pack(top, content), 9, mtime=0)


def read_members(raw, top):
    files = {}
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as tar:
        for member in tar:
            parts = member.name.split("/")
            if parts[0] != top or len(parts) < 2 or {"", ".", ".."} & set(parts):
                raise ValueError(f"unsafe path in the archive: {member.name}")
            if member.issym() or member.islnk():
                raise ValueError(f"link in the archive: {member.name}")
            if not member.isreg():
                raise ValueError(f"not a regular file: {member.name}")
            name = "/".join(parts[1:])
            if name in files:
                raise ValueError(f"file twice in the archive: {name}")
            files[name] = tar.extractfile(member).read()
    return files


def check_privacy(files, record, allow_local_paths, own):
    """Refuse names of the builder, or return the finding that was accepted for the program."""
    accepted = ""
    for name, data in files.items():
        # They are no secret of the builder, although they contain the user name.
        text = data
        for address in ADDRESSES:
            text = text.replace(address, b"")
        paths, mine = len(LOCAL_PATH.findall(data)), [label for label, value in own.items() if value in text]
        if not paths and not mine:
            continue
        found = f"privacy: {name} holds {paths} path(s) below a home folder" + (f"; it names the {' and '.join(mine)} of this machine" if mine else "")
        # A program can be rebuilt with remapped paths. A text with such a path is a mistake in the text.
        if name != "bin/trk":
            raise ValueError(found)
        if not allow_local_paths:
            raise ValueError(f"{found}; rebuild it with remapped paths, or pass --allow-local-paths for a candidate that stays here")
        accepted = found
    if record["local_paths_in_binary"] != len(LOCAL_PATH.findall(files["bin/trk"])):
        raise ValueError("BUILD.json does not count the local paths of the program")
    return accepted


def inspect(data, name, allow_local_paths=False, own=None):
    """Check an archive against its own record and the rules, and return that record and the files.

    The returned record also has the accepted privacy finding, or an empty text.
    """
    top = name.removesuffix(".tar.gz")
    raw = gzip.decompress(data)
    files = read_members(raw, top)
    if BUILD not in files:
        raise ValueError(f"missing in the archive: {BUILD}")
    record = json.loads(files[BUILD])
    listed = record["files"]
    missing = (REQUIRED | set(listed)) - set(files)
    if missing:
        raise ValueError(f"missing in the archive: {', '.join(sorted(missing))}")
    unexpected = [file for file in files if not PLACES.fullmatch(file) or file != BUILD and file not in listed]
    if unexpected:
        raise ValueError(f"unexpected in the archive: {', '.join(sorted(unexpected))}")
    changed = [file for file, digest in listed.items() if sha(files[file]) != digest]
    if changed:
        raise ValueError(f"changed since the build: {', '.join(changed)}")
    target = record["target"]
    check_target(target)
    if (record["name"], top) != ("trk", f"trk-{record['version']}-{target}") or record["binary_sha256"] != listed["bin/trk"]:
        raise ValueError("BUILD.json describes another archive")
    check_executable(files["bin/trk"], target)
    finding = check_privacy(files, record, allow_local_paths, personal() if own is None else own)
    if pack(top, files) != raw:
        raise ValueError("the order, owner, mode or time of an entry differs from a build")
    return record | {"finding": finding}, files


def checksums(text):
    sums = {}
    for line in text.splitlines():
        match = re.fullmatch(r"([0-9a-f]{64})  ([A-Za-z0-9._+-]+)", line)
        if not match or match[2] in sums:
            raise ValueError(f"unusable line in SHA256SUMS: {line!r}")
        sums[match[2]] = match[1]
    return sums


def unpack(files, folder):
    """Write the checked files of an archive below folder, the program as an executable."""
    for name, data in files.items():
        (folder / name).parent.mkdir(parents=True, exist_ok=True)
        (folder / name).write_bytes(data)
    (folder / "bin/trk").chmod(0o755)


def verify(path, allow_local_paths=False, own=None):
    data = path.read_bytes()
    if checksums((path.parent / "SHA256SUMS").read_text()).get(path.name) != sha(data):
        raise ValueError(f"checksum of {path.name} differs from SHA256SUMS")
    return inspect(data, path.name, allow_local_paths, own)


def version_of(binary):
    return subprocess.run([binary.resolve(), "--version"], capture_output=True, text=True, check=True, timeout=30).stdout


def build(binaries, output, source_revision, *, manuals_from=None, package_revision=1, allow_local_paths=False, root=ROOT):
    """Write the archives of all given programs and SHA256SUMS into a new folder, or nothing."""
    version = cargo_version(root)
    for target in binaries:
        check_target(target)
    # The pages are the same on every platform, but only a program of this machine can print them.
    source = manuals_from or binaries.get(host_target())
    if source is None:
        raise ValueError("none of the programs runs here: pass --manuals-from with a trk built from the same source")
    if (said := version_of(source)) != f"trk {version}\n":
        raise ValueError(f"{source.name} says {said.strip()!r}, not version {version}")
    pages = {f"share/man/man1/{name}": page for name, page in manuals.manuals(source).items()}
    archives = {}
    for target, path in binaries.items():
        program = path.read_bytes()
        check_executable(program, target)
        files = pages | {"bin/trk": program,
                         "share/doc/trk/README.md": (root / "packaging/usage.md").read_bytes(),
                         "share/doc/trk/LICENSE": (root / "LICENSE").read_bytes(),
                         "share/doc/trk/THIRD_PARTY_NOTICES.txt": notices.third_party(root, target, program)}
        name, data = assemble(target, version, files, source_revision, package_revision)
        inspect(data, name, allow_local_paths)
        archives[name] = data
    output.mkdir(parents=True)
    for name, data in archives.items():
        (output / name).write_bytes(data)
    (output / "SHA256SUMS").write_text("".join(f"{sha(data)}  {name}\n" for name, data in sorted(archives.items())))
    return [output / name for name in sorted(archives)]


def build_command(target, root=ROOT, environment=os.environ, *, host=None, sysroot=None):
    """The release build for one target. The compiler writes neutral folders in place of the builder's.

    A Mac builds for Linux too: with the linker and the C library that come with Rust, and a C compiler for SQLite and ring."""
    check_target(target)
    home = Path(environment.get("HOME") or Path.home())
    # The last match wins, so the folders inside the home folder follow it.
    places = [(home, "/build"), (Path(environment.get("CARGO_HOME") or home / ".cargo"), "/cargo"),
              (Path(environment.get("RUSTUP_HOME") or home / ".rustup"), "/rustup"), (root, "/source")]
    if any(" " in str(old) for old, _ in places):
        raise ValueError("cannot remap a folder with a space in its path for the C compiler")
    rust = [f"--remap-path-prefix={old}={new}" for old, new in places]
    # SQLite and ring are C code, which the Rust flag does not reach.
    c = " ".join([environment.get("CFLAGS", ""), *(f"-ffile-prefix-map={old}={new}" for old, new in places)]).strip()
    environment = {**environment, "CFLAGS": c}
    if (host or host_target()) == MAC != target:
        sysroot = sysroot or subprocess.run(["rustc", "--print", "sysroot"], capture_output=True, text=True, check=True).stdout.strip()
        rust += [f"-Clinker={sysroot}/lib/rustlib/{MAC}/bin/rust-lld", "-Clinker-flavor=ld.lld", "-Clink-self-contained=yes"]
        tool, name = Path(__file__).with_name("zig.sh"), target.replace("-", "_")
        environment |= {f"CC_{name}": f"{tool} cc", f"AR_{name}": f"{tool} ar", "TRK_ZIG_TARGET": f"{target.split('-')[0]}-linux-musl"}
    command = ["cargo", "build", "--release", "--locked", "--target", target]
    return command, {**environment, "CARGO_ENCODED_RUSTFLAGS": "\x1f".join(rust)}


def compile_program(target, root=ROOT):
    """Compile from a clean checkout and return the program and its revision. Takes minutes."""
    def git(*args):
        return subprocess.run(["git", "-C", root, *args], capture_output=True, text=True, check=True).stdout.strip()

    if git("status", "--porcelain"):
        raise ValueError("the checkout has uncommitted changes, so no revision describes it")
    revision = git("rev-parse", "HEAD")
    command, environment = build_command(target, root)
    subprocess.run(command, cwd=root, env=environment, check=True)
    return Path(environment.get("CARGO_TARGET_DIR") or root / "target") / target / "release/trk", revision


def formula(dist, url, homepage, allow_local_paths=False):
    """Fill the formula with the addresses and digests of the checked archives in dist."""
    url = url.rstrip("/")
    for address in (url, homepage):
        # The address goes into Ruby code and into a file that others see: no user, query, quote or interpolation.
        if not re.fullmatch(r"(?:https://[A-Za-z0-9.-]+(?::[0-9]+)?|file://)(?:/[A-Za-z0-9._~%+-]*)*", address):
            raise ValueError(f"not a plain https or file address without user, query or fragment: {address}")
    sums = checksums((dist / "SHA256SUMS").read_text())
    version = cargo_version()
    names = {target: f"trk-{version}-{target}.tar.gz" for target in TARGETS}
    if strange := sorted(set(sums) - set(names.values())):
        raise ValueError(f"unsupported platform or version in SHA256SUMS: {', '.join(strange)}; the formula covers {', '.join(TARGETS)}")
    if missing := [target for target, name in names.items() if name not in sums]:
        raise ValueError(f"SHA256SUMS lists no archive for {', '.join(missing)}")
    records = [verify(dist / name, allow_local_paths)[0] for name in names.values()]
    builds = {(record["package_revision"], record["source_revision"]) for record in records}
    if len(builds) != 1:
        raise ValueError("the archives come from different builds")
    values = {"homepage": homepage, "url": url, "version": version,
              # The first package of a version has no line, because Homebrew counts from 0 and shows every other number behind the version.
              "revision": f"  revision {again}\n" if (again := records[0]["package_revision"] - 1) else ""}
    values |= {f"sha256_{target}": sums[name] for target, name in names.items()}
    text = (Path(__file__).with_name("homebrew") / "trk.rb.in").read_text()
    for key, value in values.items():
        text = text.replace("{{" + key + "}}", value)
    if "{{" in text:
        raise ValueError("unfilled placeholder in the formula")
    return text


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)

    def command(name, help, *arguments):
        added = commands.add_parser(name, help=help)
        for flag, options in arguments:
            added.add_argument(flag, **options)

    path, needed = {"type": Path}, {"required": True}
    accept = ("--allow-local-paths", {"action": "store_true", "help": "accept a program that names its builder or the builder's folders"})
    command("compile", "run the release build with cargo", ("target", {"choices": TARGETS}))
    command("build", "write archives and SHA256SUMS into a new folder", ("binaries", {"nargs": "+", "metavar": "TARGET=PATH"}),
            ("--output", path | needed), ("--source-revision", needed | {"help": "full commit hash, or unknown"}),
            ("--manuals-from", path), ("--package-revision", {"type": int, "default": 1}), accept)
    command("verify", "check an archive against SHA256SUMS beside it", ("archive", path), accept)
    command("formula", "write the Homebrew formula", ("dist", path), ("--url", needed | {"help": "folder that holds the archives"}),
            ("--homepage", needed), ("--output", path | needed), accept)
    args = parser.parse_args()
    try:
        if args.command == "compile":
            program, revision = compile_program(args.target)
            print(f"{program}\nsource revision {revision}")
        elif args.command == "build":
            inputs = dict(item.split("=", 1) for item in args.binaries if "=" in item)
            if len(inputs) != len(args.binaries):
                parser.error("name each program once, as TARGET=PATH")
            for made in build({target: Path(value) for target, value in inputs.items()}, args.output, args.source_revision,
                              manuals_from=args.manuals_from, package_revision=args.package_revision,
                              allow_local_paths=args.allow_local_paths):
                print(f"{sha(made.read_bytes())}  {made}")
        elif args.command == "verify":
            record, files = verify(args.archive, args.allow_local_paths)
            print(f"{args.archive.name}: ok, {len(files)} files, {record['target']}, source {record['source_revision']}")
            if record["finding"]:
                print(f"WARNING {record['finding']}; do not hand it out")
        else:
            args.output.write_text(formula(args.dist, args.url, args.homepage, args.allow_local_paths))
            print(args.output)
    except (OSError, ValueError, KeyError, tarfile.TarError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"error: {error}\n")


if __name__ == "__main__":
    main()
