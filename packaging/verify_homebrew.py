"""Check a generated formula against the archives beside SHA256SUMS, without installing anything (PK-03)."""

import argparse
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tarfile
import tempfile
from urllib.parse import unquote, urlsplit

import distribution

STANDIN = Path(__file__).with_name("homebrew") / "standin.rb"
PROBE = Path(__file__).with_name("homebrew") / "probe.rb"
PLATFORMS = {"macos arm": distribution.MAC, "linux intel": distribution.INTEL, "linux arm": distribution.ARM}
# What would change the Homebrew installation or needs the network. Nothing here runs it.
LATER = {
    "brew style": "brew style FORMULA  (on 2026-12-30 it wanted to download Ruby gems first)",
    "brew audit": "brew tap-new OWNER/TAP --no-git && cp FORMULA \"$(brew --repository OWNER/TAP)/Formula/\" && brew audit --strict OWNER/TAP/trk",
    "brew install": "brew install OWNER/TAP/trk && brew test OWNER/TAP/trk && brew uninstall OWNER/TAP/trk",
}


def ruby(*args, **kwargs):
    result = subprocess.run(["ruby", *map(str, args)], capture_output=True, text=True, timeout=60, **kwargs)
    if result.returncode:
        raise ValueError(result.stderr.strip()[:400])
    return result.stdout


def facts(formula, system, arch):
    return json.loads(ruby(STANDIN, formula, system, arch))


def belongs(fact, target, dist, allow_local_paths):
    """The address and digest that one platform gets must be those of its own archive."""
    name = f"trk-{fact['version']}-{target}.tar.gz"
    address = urlsplit(fact["url"] or "")
    if address.path.rsplit("/", 1)[-1] != name:
        raise ValueError(f"address does not end in {name}: {fact['url']}")
    record, _ = distribution.verify(dist / name, allow_local_paths)
    if fact["sha256"] != distribution.sha((dist / name).read_bytes()) or record["version"] != fact["version"]:
        raise ValueError(f"digest or version is not that of {name}")
    if address.scheme == "file" and distribution.sha(Path(unquote(address.path)).read_bytes()) != fact["sha256"]:
        raise ValueError(f"the file at {fact['url']} is not the checked archive")
    return name


def stage(formula, staging, prefix, system, arch):
    """Run install and test as Homebrew would, from the unpacked archive into a disposable prefix."""
    with tempfile.TemporaryDirectory(prefix="trk-formula-test-") as testpath:
        ruby(STANDIN, Path(formula).resolve(), system, arch, Path(prefix).resolve(), testpath, cwd=staging,
             env={"HOME": testpath, "PATH": os.environ["PATH"], "LC_ALL": "C"})
    return sorted(str(path.relative_to(prefix)) for path in Path(prefix).rglob("*") if path.is_file())


def stage_archive(formula, dist, host, allow_local_paths):
    system, arch = next(name for name, target in PLATFORMS.items() if target == host).split()
    with tempfile.TemporaryDirectory(prefix="trk-formula-") as temporary:
        name = f"trk-{facts(formula, system, arch)['version']}-{host}.tar.gz"
        _, files = distribution.verify(dist / name, allow_local_paths)
        staging, prefix = Path(temporary) / "staging", Path(temporary) / "prefix"
        distribution.unpack(files, staging)
        installed = stage(formula, staging, prefix, system, arch)
        if installed != sorted(files) or any((prefix / path).read_bytes() != data for path, data in files.items()):
            raise ValueError(f"installed files differ from the archive: {installed}")
    return f"{len(installed)} files installed by a stand-in, test block passed"


def ask_brew(formula, dist):
    """Homebrew's own reading of the formula, with the network and writing to its folder forbidden."""
    prefix = subprocess.run(["brew", "--repository"], capture_output=True, text=True, check=True).stdout.strip()
    sandbox = f'(version 1)(allow default)(deny network*)(deny file-write* (subpath "{prefix}"))'
    quiet = os.environ | {"HOMEBREW_NO_AUTO_UPDATE": "1", "HOMEBREW_NO_ANALYTICS": "1", "HOMEBREW_NO_INSTALL_CLEANUP": "1"}
    result = subprocess.run(["sandbox-exec", "-p", sandbox, "brew", "ruby", str(PROBE), str(formula)],
                            env=quiet, capture_output=True, text=True, timeout=120)
    if result.returncode:
        raise ValueError(result.stderr.strip()[:400])
    said = json.loads(result.stdout.splitlines()[-1])
    for platform, fact in said.items():
        standin = facts(formula, *platform.split())
        if any(fact[key] != standin[key] for key in ("url", "sha256", "version", "requires")) or "git" not in fact["dependencies"]:
            raise ValueError(f"Homebrew takes something else on {platform}: {fact}")
    return "Homebrew takes the same address, digest, version and requirement on all four platforms"


def check(formula, dist, *, install=True, brew=True, allow_local_paths=False):
    formula, dist = Path(formula).resolve(), Path(dist).resolve()
    results = []

    def attempt(name, action):
        try:
            results.append((name, "passed", action() or ""))
        except (OSError, ValueError, KeyError, TypeError, tarfile.TarError, subprocess.SubprocessError) as error:
            results.append((name, "failed", str(error)))

    if not shutil.which("ruby"):
        return [(name, "not run", "ruby is not installed") for name in ("syntax", *PLATFORMS, "macos intel refused")]
    attempt("syntax", lambda: ruby("-c", formula).strip())
    for platform, target in PLATFORMS.items():
        attempt(platform, lambda: belongs(facts(formula, *platform.split()), target, dist, allow_local_paths))

    def refused():
        if facts(formula, "macos", "intel")["requires"] != ["arch arm64"]:
            raise ValueError("an Intel Mac is not refused")
        return "requires arm64"

    attempt("macos intel refused", refused)
    host = distribution.host_target()
    if install and host:
        attempt("install and test", lambda: stage_archive(formula, dist, host, allow_local_paths))
    else:
        results.append(("install and test", "not run", "no archive runs on this machine" if install else "left out"))
    # sandbox-exec is what keeps brew from touching anything, so without it brew is not asked.
    if brew and shutil.which("brew") and shutil.which("sandbox-exec"):
        attempt("brew reading", lambda: ask_brew(formula, dist))
    else:
        results.append(("brew reading", "not run", "needs brew and sandbox-exec" if brew else "left out"))
    return results + [(name, "not run", command) for name, command in LATER.items()]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("formula", type=Path)
    parser.add_argument("dist", type=Path, help="folder with the archives and SHA256SUMS")
    parser.add_argument("--allow-local-paths", action="store_true")
    args = parser.parse_args()
    results = check(args.formula, args.dist, allow_local_paths=args.allow_local_paths)
    for name, status, detail in results:
        print(f"{status:8} {name:20} {detail}")
    sys.exit(1 if any(status == "failed" for _, status, _ in results) else 0)


if __name__ == "__main__":
    main()
