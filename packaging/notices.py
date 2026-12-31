"""Third-party notices for the program of one target, from Cargo.lock, the locked crate archives and the Rust toolchain."""

import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import tarfile
import tomllib

# Licenses whose duties a file of notices fulfils. Another one stops the build until somebody has read it.
REVIEWED_LICENSES = {"MIT", "Apache-2.0", "ISC", "BSD-3-Clause", "Zlib", "Unicode-3.0", "CDLA-Permissive-2.0", "Unlicense"}
# (name, version): why a linked dependency may ship without a text of its own. None needs it in the lock of 2026-12-30.
EXCEPTIONS = {}
# The bundled texts and the musl version were established for this release line of Rust.
REVIEWED_RUST = "1.98."
TEXTS = Path(__file__).with_name("licenses")
PINNED = {"compiler-builtins-1.98.1-LICENSE.txt": "ab6eec6caf0fa5775e411c7a8bc6a45c4ef2956b0980b157ab74fc5cd62a928b",
          "musl-1.2.5-NOTICES.txt": "7d6b28e7ba3c116ff9ad3cb1f48d14470abea99f34b3118720183fac85aae9ce"}
NOTICE_NAME = re.compile(r"(license|licence|copying|copyright|notice|unlicense)($|[._-])", re.I)
# ring states the terms of many files only at their top.
COMMENT = re.compile(rb"/\*.*?\*/|(?:^[ \t]*(?://|#)[^\n]*\n)+", re.S | re.M)


def sha(data):
    return hashlib.sha256(data).hexdigest()


def reviewed(expression):
    return any(all(part.strip() in REVIEWED_LICENSES for part in choice.split(" AND "))
               for choice in re.split(r" OR |/", expression or ""))


def linked(metadata):
    """The packages whose code ends up in the program: no build or test dependencies and no macros."""
    packages = {package["id"]: package for package in metadata["packages"]}
    nodes = {node["id"]: node for node in metadata["resolve"]["nodes"]}
    root = metadata["resolve"]["root"]
    seen, waiting = {root}, [root]
    while waiting:
        for dependency in nodes[waiting.pop()]["deps"]:
            found = dependency["pkg"]
            macro = any("proc-macro" in part["kind"] for part in packages[found]["targets"])
            if found not in seen and not macro and any(kind["kind"] is None for kind in dependency["dep_kinds"]):
                seen.add(found)
                waiting.append(found)
    return sorted((packages[found] for found in seen - {root}), key=lambda p: (p["name"], p["version"]))


def crate(package, checksum):
    """The files of the archive that Cargo.lock names, so that no edited source folder speaks for it."""
    folder = Path(package["manifest_path"]).parent
    data = (folder.parents[2] / "cache" / folder.parent.name / f"{folder.name}.crate").read_bytes()
    if sha(data) != checksum:
        raise ValueError(f"crate archive of {folder.name} differs from Cargo.lock")
    with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as tar:
        return {member.name.split("/", 1)[1]: tar.extractfile(member).read() for member in tar if member.isfile()}


def sqlite_section(files):
    header = files.get("sqlite3/sqlite3.h", b"")
    version = re.search(rb'#define SQLITE_VERSION\s+"([0-9.]+)"', header)
    statement = re.search(rb"\*\* The author disclaims copyright.*?never taking more than you give\.", header, re.S)
    if not version or not statement:
        raise ValueError("the bundled SQLite no longer states its terms as reviewed")
    return f"SQLite {version[1].decode()}, bundled by libsqlite3-sys and linked into trk. It is in the public domain.", statement[0].decode()


def ring_section(files):
    blocks = {}
    for path, data in sorted(files.items()):
        if path.rsplit(".", 1)[-1] in ("rs", "c", "h", "S", "pl", "inl", "inc", "asm"):
            for block in COMMENT.findall(data):
                if re.search(rb"copyright|permission is|licen[cs]ed under", block, re.I):
                    blocks.setdefault(block.strip().decode("utf-8", "replace"), {})[path] = None
    if not blocks:
        raise ValueError("found no source notices in ring")
    note = ""
    if "third_party/fiat/AUTHORS" not in files:
        note = "\nthird_party/fiat/LICENSE refers to a file AUTHORS that the ring crate does not contain."
    return (f"ring: notices from the top of its source files.{note}",
            "\n\n".join(f"Files: {', '.join(paths)}\n{block}" for block, paths in blocks.items()))


def bundled(name):
    data = (TEXTS / name).read_bytes()
    if sha(data) != PINNED[name]:
        raise ValueError(f"bundled text changed since its review: {name}")
    return data.decode()


def section(title, text):
    return f"\n{'=' * 78}\n{title}\n{'=' * 78}\n{text.strip(chr(10))}\n"


def render(target, packages, sources, tool):
    texts, rows, extra = {}, [], []
    for package in packages:
        name, version, expression = package["name"], package["version"], package.get("license")
        if not reviewed(expression):
            raise ValueError(f"unreviewed license of {name} {version}: {expression}")
        files = sources[name, version]
        found = [path for path in sorted(files)
                 if not path.endswith(".rs") and NOTICE_NAME.match(path.rsplit("/", 1)[-1]) or path == package.get("license_file")]
        if not found and (name, version) not in EXCEPTIONS:
            raise ValueError(f"no license text for {name} {version}: add a reviewed exception with its reason")
        rows.append(f"{name} {version}  {expression}" + ("" if found else f"  (exception: {EXCEPTIONS[name, version]})"))
        for path in found:
            texts.setdefault(files[path].decode("utf-8", "replace").strip("\n"), []).append(f"{name} {version} {path}")
        if name == "libsqlite3-sys":
            extra.append(sqlite_section(files))
        if name == "ring":
            extra.append(ring_section(files))
    if not tool["release"].startswith(REVIEWED_RUST):
        raise ValueError(f"review the texts for the standard library and musl of Rust {tool['release']} first")
    output = [f"Third-party notices for trk, built for {target}.\n"
              "They cover the code of others only. The license of trk itself is in LICENSE beside this file.\n",
              section("Dependencies linked into the program", "\n".join(rows))]
    output += [section("Used by: " + ", ".join(users), text) for text, users in texts.items()]
    output += [section(title, text) for title, text in extra]
    output.append(section(f"Rust standard library, Rust {tool['release']}, commit {tool['commit']}",
                          "The documents below come with that toolchain, unchanged."))
    output += [section(f"Rust distribution: {name}", data.decode()) for name, data in tool["documents"].items()]
    output.append(section("Rust compiler-builtins (text of Rust 1.98.1)", bundled("compiler-builtins-1.98.1-LICENSE.txt")))
    if target.endswith("-linux-musl"):
        output.append(section("musl 1.2.5, the C library linked into the Linux program", bundled("musl-1.2.5-NOTICES.txt")))
    return "".join(output).encode()


def toolchain():
    def rustc(*args):
        return subprocess.run(["rustc", *args], capture_output=True, text=True, check=True).stdout

    fields = dict(line.split(": ", 1) for line in rustc("-vV").splitlines() if ": " in line)
    folder = Path(rustc("--print", "sysroot").strip()) / "share/doc/rust"
    library = (folder / "COPYRIGHT-library.html").read_bytes()
    named = re.findall(rb"[A-Za-z0-9.-]+", b" ".join(re.findall(rb"License:</b> ([^<]+)", library)))
    documents = {"COPYRIGHT-library.html": library}
    for license in sorted({word.decode() for word in named}):
        if (text := folder / "licenses" / f"{license}.txt").is_file():
            documents[f"licenses/{license}.txt"] = text.read_bytes()
    return {"release": fields["release"], "commit": fields["commit-hash"], "documents": documents}


def third_party(root, target, program):
    tool = toolchain()
    # The standard library leaves its commit in the program. Notices of another toolchain would describe other code.
    others = {found.decode() for found in re.findall(rb"/rustc/([0-9a-f]{40})/", program)} - {tool["commit"]}
    if others:
        raise ValueError(f"the program was built with another Rust ({', '.join(sorted(others))}) than the one here")
    command = ["cargo", "metadata", "--offline", "--locked", "--format-version", "1", "--filter-platform", target]
    metadata = json.loads(subprocess.run(command, cwd=root, capture_output=True, text=True, check=True).stdout)
    lock = {(p["name"], p["version"]): p.get("checksum") for p in tomllib.loads((root / "Cargo.lock").read_text())["package"]}
    packages = linked(metadata)
    sources = {(p["name"], p["version"]): crate(p, lock[p["name"], p["version"]]) for p in packages}
    return render(target, packages, sources, tool)
