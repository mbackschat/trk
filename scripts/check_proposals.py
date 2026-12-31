"""Verify the proposal register against committed drafts and one fresh Tracker snapshot."""

from collections import defaultdict
from dataclasses import dataclass
import json
from pathlib import Path
import re
import subprocess
import sys


ROOT = Path(__file__).resolve().parents[1]
FOLDER = ROOT / "docs/proposals"
PREFIX = "docs/proposals/README.md#"


@dataclass(frozen=True)
class Decision:
    revision: str
    issue: str
    retired: bool
    references: tuple[str, ...] = ()


def register(text):
    decisions = {}
    sections = {"### Approved designs": False, "### Retired designs": True}
    retired = None
    for line in text.splitlines():
        if line.startswith("#"):
            retired = sections.get(line)
        if retired is None or not line.startswith("|") or line.startswith(("| Design |", "| ---")):
            continue
        row = re.fullmatch(r'\| <a name="([a-z0-9-]+)"></a>([^|]+) \| `([0-9a-f]{7,40})` \| (TRK-[1-9]\d*) \| [^|]+ \| ([^|]+) \|', line)
        if not row:
            raise ValueError(f"invalid decision row {line}")
        key, title, revision, issue, lasting = row.groups()
        if key in decisions or any(d.issue == issue for d in decisions.values()):
            raise ValueError(f"repeated decision or delivery issue {key} {issue}")
        if not retired and not title.endswith(f"]({key}.md)"):
            raise ValueError(f"{key} must link to its approved draft")
        decisions[key] = Decision(revision, issue, retired, tuple(re.findall(r"\]\(([^)]+)\)", lasting)))
    if not decisions:
        raise ValueError("no decision rows found")
    return decisions


def compare(decisions, rows):
    by_name = {}
    children = defaultdict(list)
    linked = defaultdict(list)
    errors = []
    for row in rows:
        name = row["name"]
        if not re.fullmatch(r"TRK-[1-9]\d*", name) or name in by_name:
            raise ValueError(f"unexpected tracker or repeated issue {name}")
        by_name[name] = row
        if row["parent"] is not None:
            children[f'TRK-{row["parent"]}'].append(name)
        for link in row["links"]:
            if link["url"].startswith(PREFIX):
                linked[link["url"][len(PREFIX):]].append(name)
    for key, decision in decisions.items():
        name = decision.issue
        found = linked.pop(key, [])
        if found != [name]:
            errors.append(f"{key} expected one backlink from {name}, found {', '.join(found) or 'none'}")
        if name not in by_name:
            continue
        root = by_name[name]
        if root["batch"] or root["parent"] is not None:
            errors.append(f"{key} needs an ordinary top-level issue, check {name}")
            continue
        if decision.retired:
            pending = [name]
            while pending:
                current = pending.pop()
                if by_name[current]["state"] != "Done":
                    errors.append(f"{key} retired with {current} in {by_name[current]['state']}")
                pending.extend(children[current])
    for key, names in linked.items():
        errors.append(f"unknown decision {key} on {', '.join(names)}")
    return errors


def issues():
    args = ["trk", "ls", "--fresh", "--all", "--limit", "100000", "--json", "name,parent,batch,state,links"]
    return json.loads(subprocess.run(args, cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True).stdout)


def drafts(decisions):
    paths = [f"{d.revision}:docs/proposals/{key}.md" for key, d in decisions.items()]
    kinds = subprocess.run(["git", "cat-file", "--batch-check=%(objecttype)"], cwd=ROOT, check=True,
                           input="\n".join(paths) + "\n", text=True, stdout=subprocess.PIPE).stdout.splitlines()
    errors = []
    for (key, decision), path, kind in zip(decisions.items(), paths, kinds, strict=True):
        if kind != "blob":
            errors.append(f"cannot read {path}, check revision and local history")
        draft = FOLDER / f"{key}.md"
        if decision.retired:
            if draft.exists():
                errors.append(f"{key} retired but the superseded draft remains")
        elif f"](README.md#{key})" not in draft.read_text(encoding="utf-8"):
            errors.append(f"missing link to the decision in {key}.md")
    return errors


def anchors(text):
    """The names GitHub gives to headings, and the explicit ones."""
    found = set(re.findall(r'<a name="([^"]+)"', text))
    for heading in re.findall(r"^#+ (.+?)\s*$", text, re.MULTILINE):
        plain = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", heading).lower()
        found.add(re.sub(r"[^\w\- ]", "", plain).replace(" ", "-"))
    return found


def references(decisions, folder=FOLDER):
    """What remains of a retired draft is only what these links lead to."""
    errors = []
    for key, decision in decisions.items():
        if not decision.references:
            errors.append(f"{key} names no lasting reference")
        for target in decision.references:
            path, _, anchor = target.partition("#")
            page = folder / path
            if not page.is_file():
                errors.append(f"{key} refers to {target}, which does not exist")
            elif anchor and anchor not in anchors(page.read_text(encoding="utf-8")):
                errors.append(f"{key} refers to {target}, which has no such section")
    return errors


def main():
    try:
        decisions = register((FOLDER / "README.md").read_text(encoding="utf-8"))
        errors = drafts(decisions) + references(decisions) + compare(decisions, issues())
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        sys.exit(f"proposal verification incomplete: {error}")
    if errors:
        sys.exit("\n".join(errors))
    print(f"{len(decisions)} decisions verified against original drafts and Tracker")


if __name__ == "__main__":
    main()
