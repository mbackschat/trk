"""Prints the tests of the suite that fit the changes since the last commit, for `scripts/check.sh commit`.

Certain are the changed tests, those that name a check whose line has changed, and for documents those that read documents. The rest of the
places goes to the modules that usually changed together with the changed files, which the history knows better than a table that somebody
has to maintain. Related tests that did not fit wait in a file of this computer. They come before the less likely ones in the next checks, until
they have passed: a red one was once pushed because nobody ran later what the check had named (TRK-350).

`affected.py --ran FILTER...` takes off the list what has passed, and `affected.py --waiting` prints the list.
"""

from collections import Counter, defaultdict
import json
from pathlib import Path
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
SUITE = "tests/suite/"
# About half a second each with four threads (2027-01-02), so that the tests of a usual change take less than a minute.
MOST = 100
# A commit that touched more test files than this says nothing about what belongs together.
WIDE = 12
# A module with the name of the changed file, and one with a changed test, come before what the history says.
NAMESAKE, BESIDE = 2, 3
# The least share of a file's history that makes a module related. Below it stand modules that changed along once. With it about 100 tests are
# related to a usual commit, without it 300 to 600, and the list would never become empty (25 commits, 2027-01-02).
RELATED = 0.03
WAITING = ROOT / "target/waiting-tests.json"
# They read the documents through a helper or a list of files.
BACKENDS = {"git", "server", "folder"}
READERS = {"architecture", "vocabulary", "guides"}
READS = re.compile(r'CARGO_MANIFEST_DIR|include_str!\("(?:\.\./)+(?:docs/|README)')
CHECK = re.compile(r"\b([A-Z]{2})-(\d{2,3})\b")
DOCUMENTS = re.compile(r"^(docs/(?!research/|proposals/).*\.md|README\.md|CLAUDE\.md|src/cli/guide-agents\.md)$")


def git(*words, root=ROOT):
    return subprocess.run(["git", *words], cwd=root, capture_output=True, text=True, check=True).stdout


def module(path):
    """`tests/suite/screen/rows.rs` holds `screen::rows`."""
    return path.removeprefix(SUITE).removesuffix(".rs").replace("/", "::")


def tests_in(text):
    """Name, first and last line and the source of each test. rustfmt puts the end of a function below its beginning."""
    lines, found, marked = text.split("\n"), [], None
    for number, line in enumerate(lines, 1):
        if line.strip().startswith("#[test]"):
            marked = number
        elif "#[ignore" in line:
            marked = None
        elif marked and (start := re.match(r"(\s*)fn (\w+)\(", line)):
            end = next((n for n in range(number, len(lines)) if lines[n] == start[1] + "}"), len(lines) - 1)
            found.append((start[2], marked, end + 1, "\n".join(lines[marked - 1 : end + 1])))
            marked = None
    return found


def changes(root=ROOT):
    """The new line numbers and the texts of all changed lines by file."""
    numbers, texts, path, at = defaultdict(set), defaultdict(list), None, 0
    for line in git("diff", "HEAD", "-U0", "--no-color", "--no-ext-diff", "--no-renames", "--src-prefix=a/", "--dst-prefix=b/", root=root).split("\n"):
        if line.startswith("diff --git "):
            path = line.rsplit(" b/", 1)[1]
            numbers[path], texts[path]
        elif hunk := re.match(r"@@ -\S+ \+(\d+)", line):
            at = int(hunk[1])
            # Where something was only taken away, the line before it stands for it.
            numbers[path].add(at)
        elif line.startswith("+") and not line.startswith("+++ "):
            numbers[path].add(at)
            texts[path].append(line[1:])
            at += 1
        elif line.startswith("-") and not line.startswith("--- "):
            texts[path].append(line[1:])
    for path in git("ls-files", "--others", "--exclude-standard", root=root).split():
        try:
            lines = (root / path).read_text().split("\n")
        except (UnicodeDecodeError, FileNotFoundError):
            continue
        numbers[path], texts[path] = set(range(1, len(lines) + 1)), lines
    return numbers, texts


def together(root=ROOT):
    """How often each test module has changed with a file, less for each other one in the same commit."""
    found = defaultdict(Counter)
    for commit in git("log", "-n", "500", "--name-only", "--format=%x00", root=root).split("\0"):
        files = commit.split()
        tested = [module(path) for path in files if path.startswith(SUITE)]
        if 0 < len(tested) <= WIDE:
            for path in files:
                found[path].update({name: 1 / len(tested) for name in tested})
    return found


def choose(numbers, texts, suite, history, most=MOST, waiting=()):
    """The certain tests with those that fit beside them, and the related ones that now wait."""
    certain, wanted = {}, Counter()
    names = lambda text: {f"{kind.lower()}_{number}" for kind, number in CHECK.findall(text)}
    has = lambda test, checks: any(re.search(rf"(?:^|_){check}(?:_|$)", test) for check in checks)
    checks = set().union(*(names("\n".join(lines)) for path, lines in texts.items() if not path.startswith("docs/research/")), set())
    documents = any(DOCUMENTS.match(path) for path in texts)
    mentioned = set()
    often = sum((Counter(counts) for counts in history.values()), Counter())
    for path in texts:
        if path.startswith("src/"):
            usual = Counter(history.get(path, {}))
            # A new file has no history yet, but those beside it have.
            if not usual:
                beside = [counts for other, counts in history.items() if Path(other).parent == Path(path).parent]
                usual = sum((Counter(counts) for counts in beside), Counter())
            # What changes with everything says little about this file.
            usual = {name: count / often[name] ** 0.5 for name, count in usual.items()}
            total = sum(usual.values()) or 1
            wanted.update({name: count / total for name, count in usual.items()})
            wanted.update({name: NAMESAKE for name in suite if name.split("::")[-1] == Path(path).stem})
            mentioned |= names("\n".join(suite_source(path)))
    for name, tests in suite.items():
        path = SUITE + name.replace("::", "/") + ".rs"
        for test, first, last, source in tests:
            touched = any(first <= number <= last for number in numbers.get(path, ()))
            reads = documents and (name.split("::")[0] in READERS or READS.search(source))
            if touched or reads or has(test, checks):
                certain[f"{name}::{test}"] = True
        if path in texts:
            wanted[name] += BESIDE
    # These come from a macro, so that the source does not name them.
    for path in texts:
        if path.startswith("src/storage/"):
            certain["contract::" + (Path(path).stem if Path(path).stem in BACKENDS else "sqlite") + "::"] = True
    near, related, others = [], [], []
    for name, score in wanted.most_common():
        # Those whose check the changed file names come first.
        rest = sorted((test for test, *_ in suite.get(name, [])), key=lambda test: not has(test, mentioned))
        enough = RELATED * sum(path.startswith("src/") for path in texts)
        place = near if score >= NAMESAKE else related if score >= enough else others
        place += [f"{name}::{test}" for test in rest]
    exists = {f"{name}::{test}" for name, tests in suite.items() for test, *_ in tests}
    waiting = [test for test in waiting if test in exists]
    chosen = dict(certain)
    for test in [*near, *waiting, *related, *others]:
        if len(chosen) < most:
            chosen[test] = True
    return list(chosen), [test for test in dict.fromkeys([*waiting, *near, *related]) if test not in chosen]


def suite_source(path):
    place = ROOT / path
    return [place.read_text()] if place.is_file() and place.suffix == ".rs" else []


def suite(root=ROOT):
    places = sorted((root / SUITE).rglob("*.rs"))
    return {module(place.relative_to(root).as_posix()): tests_in(place.read_text()) for place in places}


def waits(place=WAITING):
    return json.loads(place.read_text()) if place.is_file() else []


def ran(filters, place=WAITING):
    """Takes what has passed off the list. Cargo ran every test whose name contains one of the filters, and all without any."""
    left = [test for test in waits(place) if filters and not any(one in test for one in filters)]
    if left or place.is_file():
        place.write_text(json.dumps(left))
    return left


def say(left):
    if left:
        modules = Counter(test.rsplit("::", 1)[0] for test in left).most_common()
        most = ", ".join(f"{count} of {name}::" for name, count in modules[:5])
        others = f" and {len(modules) - 5} more modules" if len(modules) > 5 else ""
        print(f"{len(left)} related tests wait for the next check: {most}{others}. Before a push: scripts/check.sh waiting", file=sys.stderr)


def main(named):
    if named[:1] == ["--waiting"]:
        print("\n".join(waits()))
        return
    if named[:1] == ["--ran"]:
        say(ran(named[1:]))
        return
    numbers, texts = changes()
    chosen, left = choose(numbers, texts, suite(), together(), waiting=waits())
    print(f"{len(chosen)} tests for {len(texts)} changed files{' and those you have named' if named else ''}", file=sys.stderr)
    # Noted before they run, so that a check that breaks off forgets nothing. Those that run now are taken off only once they have passed.
    WAITING.parent.mkdir(exist_ok=True)
    WAITING.write_text(json.dumps(list(dict.fromkeys([*waits(), *left]))))
    # A filter also finds longer names that contain it, which costs next to nothing. Without any, everything would run.
    print("\n".join([*named, *chosen] or ["architecture::"]))


if __name__ == "__main__":
    main(sys.argv[1:])
