"""Put the programs of a release into one npm package (PK-06). Usage: python3 -B packaging/npm.py dist/VERSION

It writes trk-cli-VERSION.tgz beside the archives and publishes nothing.
"""

import argparse
import gzip
import json
from pathlib import Path
import sys
import tarfile

import distribution
from distribution import MAC, TARGETS, sha

HERE = Path(__file__).with_name("npm")
LAUNCHER = HERE / "trk.sh"
HOME = "https://github.com/mbackschat/trk"


def package(dist, version):
    """Return the name and bytes of the package, made of the three checked archives in dist.

    Who builds this is not in it. Whether the archives name their builder was checked when they were made.
    """
    checked = {target: distribution.verify(dist / f"trk-{version}-{target}.tar.gz", own={}) for target in TARGETS}
    if len({record["source_revision"] for record, _ in checked.values()}) != 1:
        raise ValueError("the archives come from different builds")
    # Texts and pages are the same in all three, apart from the notices.
    common = checked[MAC][1]
    pages = {f"man/{Path(name).name}": data for name, data in common.items() if name.startswith("share/man/")}
    about = {
        "name": "trk-cli",
        "version": version,
        "description": "The project task tracker for coding agents",
        "keywords": ["issue-tracker", "coding-agents", "cli", "git"],
        "homepage": HOME,
        "repository": {"type": "git", "url": f"git+{HOME}.git"},
        "bugs": f"{HOME}/issues",
        "license": "MIT",
        "bin": {"trk": "bin/trk"},
        "man": sorted(f"./{name}" for name in pages),
        "os": ["darwin", "linux"],
        "cpu": ["arm64", "x64"],
    }
    files = pages | {
        "package.json": (json.dumps(about, indent=2) + "\n").encode(),
        "README.md": (HERE / "README.md").read_bytes(),
        "LICENSE": common["share/doc/trk/LICENSE"],
        "bin/trk": LAUNCHER.read_bytes(),
    }
    programs = set()
    for target, (_, content) in checked.items():
        programs.add(f"programs/{target}/trk")
        files[f"programs/{target}/trk"] = content["bin/trk"]
        files[f"programs/{target}/THIRD_PARTY_NOTICES.txt"] = content["share/doc/trk/THIRD_PARTY_NOTICES.txt"]
    return f"trk-cli-{version}.tgz", gzip.compress(distribution.pack("package", files, {"bin/trk"} | programs), 9, mtime=0)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("dist", type=Path, help="folder with the archives and SHA256SUMS")
    parser.add_argument("--version", default=distribution.cargo_version())
    args = parser.parse_args()
    try:
        name, data = package(args.dist, args.version)
        (args.dist / name).write_bytes(data)
    except (OSError, ValueError, KeyError, tarfile.TarError) as error:
        parser.exit(1, f"error: {error}\n")
    print(f"{sha(data)}  {args.dist / name}")


if __name__ == "__main__":
    sys.exit(main())
