#!/usr/bin/env python3
"""Prints the records of a Backlog.md folder as a file for `trk import`, docs/specs/trackers.md#import. Reads only."""

import argparse
import hashlib
import json
import pathlib
import re
import sys
import textwrap
from dataclasses import dataclass

# Nobody has claimed a task here, so a person decides who goes on with it.
STATES = {"to do": "todo", "in progress": "needs-attention", "done": "done"}
PRIORITIES = {"high": 2, "medium": 3, "low": 4}
TASK_FIELDS = {
    "id", "title", "status", "assignee", "reporter", "created_date", "updated_date",
    "labels", "milestone", "dependencies", "priority", "type", "parent_task_id",
}
LEFT_OUT = {"ordinal", "workflow_history", "field_updated_at", "creation_key"}
ISSUE_SECTIONS = {
    "Description", "Acceptance Criteria", "Implementation Plan", "Implementation Notes", "Final Summary", "Questions & answers",
}
SOURCE_ID = re.compile(r"([a-zA-Z][a-zA-Z0-9]*(?:-[a-zA-Z0-9]+)*)-([0-9]+(?:\.[0-9]+)*)")
LARGEST = 999_999_999


@dataclass
class Record:
    path: pathlib.Path
    name: str
    key: tuple
    head: dict
    body: str
    text: str


def refuse(path, problem, action="correct the source snapshot and retry"):
    # Keep one diagnostic even when a file name or supplied value contains control characters.
    sys.exit(" ".join(f"{path}: {problem}. {action}.".splitlines()))


def scalar(path, name, value):
    if value.startswith("'"):
        if re.fullmatch(r"'(?:[^']|'')*'", value):
            return value[1:-1].replace("''", "'")
        refuse(path, f"invalid quoted {name}")
    if value.startswith('"'):
        try:
            parsed = json.loads(value)
            parsed.encode("utf-8")
            return parsed
        except ValueError:
            refuse(path, f"invalid quoted {name}")
    if value.startswith(("[", "{", "&", "*", "!", ">", "|", "- ")) or re.search(r":\s", value):
        refuse(path, f"unsupported YAML value for {name}", f"write {name} as plain text or a block list and retry")
    return value


def fields(path, text, known, identity_only):
    """Read the subset of YAML written for the supported Backlog.md fields."""
    head, boundary, body = (text + "\n").partition("\n---\n")
    if not boundary or not head.startswith("---\n"):
        refuse(path, "missing or unclosed YAML front matter")

    raw, name = {}, None
    for line_number, line in enumerate(head.splitlines()[1:], 2):
        # Inside a block every indented or empty line is text, also one that looks like a comment.
        if name is not None and raw[name][0] in ("|-", ">-") and (line.startswith(" ") or not line.strip()):
            raw[name].append(line)
            continue
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        if match := re.fullmatch(r"([a-zA-Z0-9_-]+):(?:[ \t]+(.*))?", line):
            name, value = match.groups()
            if name in raw:
                refuse(path, f"duplicate {name} field")
            raw[name] = [value.strip() if value is not None else ""]
        elif line.startswith(" ") and name is not None:
            raw[name].append(line)
        else:
            refuse(path, f"unsupported front matter on line {line_number}")

    found = {}
    for name, (value, *continued) in raw.items():
        if name in LEFT_OUT or (identity_only and name != "id"):
            continue
        empty = value in ("", "[]", "{}", "null", "~") and not continued
        if name not in known:
            if not empty and (value not in ("''", '\"\"') or continued):
                refuse(path, f"unsupported field {name}", f"preserve {name} separately and remove it from this snapshot before retrying")
        elif empty:
            continue
        elif value == "":
            items = [re.fullmatch(r"  - (.*)", line) for line in continued]
            if not all(items):
                refuse(path, f"unsupported YAML structure for {name}")
            found[name] = [scalar(path, name, match[1]) for match in items]
        elif value == "|-":
            found[name] = textwrap.dedent("\n".join(continued)).rstrip()
        elif value == ">-":
            paragraphs = re.split(r"\n[ \t]*(?:\n[ \t]*)+", "\n".join(continued).strip())
            found[name] = "\n".join(" ".join(part.split()) for part in paragraphs)
        else:
            found[name] = scalar(path, name, " ".join([value, *(line.strip() for line in continued)]).strip())
    return found, body


def markdown_files(folder, place):
    place = pathlib.Path(place)
    if any((folder / part).is_symlink() for part in (place, *place.parents) if part != pathlib.Path(".")):
        refuse(place, "source folder is a symbolic link", "copy the folder into the snapshot and retry")
    directory = folder / place
    try:
        return sorted(path.relative_to(folder) for path in directory.iterdir() if path.suffix == ".md")
    except FileNotFoundError:
        return []
    except OSError:
        refuse(place, "cannot list the source folder", "check that the snapshot is readable and retry")


def identity(value):
    if not isinstance(value, str) or not (match := SOURCE_ID.fullmatch(value)):
        return None
    prefix, digits = match.groups()
    parts = [part.lstrip("0") for part in digits.split(".")]
    if any(not part or len(part) > len(str(LARGEST)) for part in parts):
        return None
    return prefix.upper(), tuple(int(part) for part in parts)


def read_record(folder, path, *, draft=False, archived=False, milestone=False):
    source = folder / path
    if source.is_symlink():
        refuse(path, "source file is a symbolic link", "copy the file into the snapshot and retry")
    try:
        text = source.read_text(encoding="utf-8-sig")
    except (OSError, UnicodeError):
        refuse(path, "cannot read the source file", "restore a readable UTF-8 copy and retry")
    known = {"id", "title"} if milestone else TASK_FIELDS
    head, body = fields(path, text, known, archived)
    name = head.get("id")
    key = identity(name)
    if key is None or (key[0] == "DRAFT") != draft or ((draft or milestone) and len(key[1]) != 1):
        refuse(path, "missing or malformed source id")
    filename_id, separator, _ = path.stem.partition(" - ")
    filename_key = identity(filename_id)
    if (filename_key is not None or separator) and filename_key != key:
        refuse(path, f"source id {name} disagrees with the filename")
    return Record(path, name, key, head, body, text)


def unique_numbers(records):
    """Source numbers can only identify one record, even after a prefix change."""
    used = {}
    for record in records:
        _, parts = record.key
        if earlier := used.get(parts):
            refuse(record.path, f"source id {record.name} conflicts with {earlier.name} in {earlier.path}")
        used[parts] = record


def string(record, field, required=False):
    value = record.head.get(field, "")
    if not isinstance(value, str) or (required and not value.strip()):
        refuse(record.path, f"{field} needs a nonempty text value")
    return value


def values(record, field):
    value = record.head.get(field, [])
    if field == "assignee" and isinstance(value, str):
        return [value] if value else []
    if not isinstance(value, list) or not all(item.strip() for item in value):
        refuse(record.path, f"{field} needs a block list of nonempty values")
    return value


def sections(path, body, known):
    """The parts of a record. Anything unknown ends the script, because it would be lost without a word."""
    parts = re.split(r"^## (.+)$", body, flags=re.M)
    titles = [title.strip() for title in parts[1::2]]
    if unknown := [title for title in titles if title not in known or titles.count(title) > 1]:
        refuse(path, f"unsupported or duplicate section {unknown[0]}")
    if parts[0].strip():
        refuse(path, "text before the first section", "move it to Description and retry")
    return {title.strip(): text.strip() for title, text in zip(parts[1::2], parts[2::2])}


def time(value):
    return re.sub(r"\.\d+", "", value) if value else None


def points(path, text):
    # Only the acceptance envelope has this meaning (Backlog.md 2.1.1, structured-sections.ts).
    if text.startswith("<!-- AC:BEGIN -->\n") and text.endswith("\n<!-- AC:END -->"):
        text = text.removeprefix("<!-- AC:BEGIN -->\n").removesuffix("<!-- AC:END -->")
    found = []
    for line in filter(str.strip, text.splitlines()):
        match = re.fullmatch(r"- \[([ xX])\] (?:#\d+ )?(.+)", line)
        if not match:
            refuse(path, f'"{line.strip()}" among the acceptance criteria')
        found.append({"text": match[2].strip(), "done": match[1] != " "})
    return found


def finished(text):
    """When it was done last. The date of the last change can be later."""
    entries = re.findall(r"^  - at: '([^']+)'\n(?:    (?!status:).*\n)*    status: Done$", text, flags=re.M)
    return time(entries[-1]) if entries else None


def reference(record, field, target, numbers, archived, include_drafts):
    key = identity(target)
    if key is None:
        refuse(record.path, f"malformed source id in {field}")
    if key == record.key:
        refuse(record.path, f"{field} refers to the same issue {target}")
    if key in numbers:
        return numbers[key]
    if key in archived:
        refuse(record.path, f"{field} refers to omitted {target}", f"restore {target} to the active snapshot or correct the reference before retrying")
    if key[0] == "DRAFT" and not include_drafts:
        refuse(record.path, f"{field} refers to draft {target}", "use --include-drafts to publish active drafts or correct the reference before retrying")
    refuse(record.path, f"{field} refers to missing {target}")


def milestone_number(record, field):
    value = string(record, field)
    if not value:
        return None
    key = identity(value)
    if key is None or len(key[1]) != 1 or key[0] == "DRAFT":
        refuse(record.path, f"malformed milestone id in {field}")
    return key[1][0]


def issue(record, numbers, archived, include_drafts, milestones):
    parts = sections(record.path, record.body, ISSUE_SECTIONS)
    postponed = record.key[0] == "DRAFT"
    status = string(record, "status").lower()
    state = "backlog" if postponed else STATES.get(status)
    if state is None:
        refuse(record.path, "unsupported or missing status", "use To Do, In Progress or Done and retry")
    created = time(string(record, "created_date"))
    updated = time(string(record, "updated_date"))
    notes = [
        f"{title}:\n\n{parts[title]}"
        for title in ("Implementation Notes", "Final Summary", "Questions & answers")
        if parts.get(title)
    ]
    assignees = values(record, "assignee")
    if state == "needs-attention":
        by = ", ".join(assignees or ["nobody"])
        notes.append(f"Was in progress there, assigned to {by}.")
    description = [parts.get("Description", "")]
    plan = parts.get("Implementation Plan", "")
    if plan:
        description.append(f"Plan:\n\n{plan}")
    if reporter := string(record, "reporter"):
        description.append(f"Backlog.md reporter: {reporter}")
    at = updated or created
    if not at:
        description.extend(notes)
    priority = string(record, "priority").lower()
    if priority and priority not in PRIORITIES:
        refuse(record.path, f"unsupported priority {priority!r}", "use high, medium or low and retry")
    labels = values(record, "labels")[:]
    if task_type := string(record, "type"):
        labels.append(task_type)
    if postponed:
        labels.append("postponed")
    parent = string(record, "parent_task_id")
    blocked_by = values(record, "dependencies")
    milestone_id = string(record, "milestone")
    if milestone_id and identity(milestone_id) not in milestones:
        refuse(record.path, f"unresolved milestone {milestone_id}")
    result = {
        "number": numbers[record.key],
        "title": string(record, "title", required=True),
        "description": "\n\n".join(filter(None, description)),
        "state": state,
        "criteria": points(record.path, parts.get("Acceptance Criteria", "")),
        "priority": PRIORITIES.get(priority, 0),
        "labels": labels,
        "parent": reference(record, "parent_task_id", parent, numbers, archived, include_drafts) if parent else None,
        "milestone": milestone_number(record, "milestone"),
        "blocked_by": [reference(record, "dependencies", other, numbers, archived, include_drafts) for other in blocked_by],
        "comments": [{"at": at, "by": "Backlog.md", "text": note} for note in notes] if at else [],
        "created": created,
        "completed": (finished(record.text) or updated) if state == "done" else None,
    }
    result["links"] = [{"kind": "other", "url": f"backlog:{record.name}"}]
    return result


def milestone(record):
    return {
        "number": milestone_number(record, "id"),
        "title": string(record, "title", required=True),
        "description": sections(record.path, record.body, {"Description"}).get("Description", ""),
    }


def draft_filename_key(path):
    key = identity(path.stem.partition(" - ")[0])
    return key if key is not None and key[0] == "DRAFT" and len(key[1]) == 1 else None


def only_drafts(folder):
    """They stay private. Nothing refers to a task, because its number in the tracker is not known here."""
    drafts = [read_record(folder, path, draft=True) for path in markdown_files(folder, "drafts")]
    unique_numbers(drafts)
    if not drafts:
        refuse(folder, "no drafts")
    if len(drafts) > 50:
        refuse(folder, f"{len(drafts)} drafts, and one plan holds 50", "convert them in parts")
    priorities = {2: "high", 3: "medium", 4: "low"}
    rows = []
    for draft in drafts:
        for field in ("parent_task_id", "dependencies", "milestone"):
            if draft.head.get(field):
                print(f"left out: {field} of {draft.name}", file=sys.stderr)
                del draft.head[field]
        converted = issue(draft, {draft.key: 1}, set(), True, set())
        texts = [converted["description"], *(comment["text"] for comment in converted["comments"])]
        row = {"ref": draft.name, "title": converted["title"], "description": "\n\n".join(filter(None, texts))}
        labels = [label for label in converted["labels"] if label != "postponed"]
        optional = {
            "criteria": [point["text"] for point in converted["criteria"]], "labels": labels, "priority": priorities.get(converted["priority"]),
        }
        rows.append(row | {name: value for name, value in optional.items() if value})
    # Another project or a changed draft is another plan.
    request = "backlog-drafts-" + hashlib.sha256(json.dumps(rows).encode()).hexdigest()[:16]
    print(json.dumps({"request": request, "issues": rows}, ensure_ascii=False, indent=1))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("folder", type=pathlib.Path, nargs="?", default="backlog", help="fixed snapshot of the Backlog.md folder")
    parser.add_argument("--include-drafts", action="store_true", help="convert active drafts to shareable Backlog issues")
    parser.add_argument("--only-drafts", action="store_true", help="print the active drafts as a plan for trk draft --from -")
    args = parser.parse_args()
    folder = args.folder
    if args.only_drafts:
        return only_drafts(folder)
    task_paths = markdown_files(folder, "tasks")
    if not task_paths:
        refuse(folder, "no Backlog.md tasks", "pass the snapshot's backlog directory and retry")
    draft_paths = markdown_files(folder, "drafts")
    archived_draft_paths = markdown_files(folder, "archive/drafts")
    tasks = [read_record(folder, path) for path in task_paths]
    old = [read_record(folder, path, archived=True) for place in ("archive/tasks", "completed") for path in markdown_files(folder, place)]
    unique_numbers([*tasks, *old])
    drafts = [read_record(folder, path, draft=True) for path in draft_paths] if args.include_drafts else []
    unique_numbers(drafts)
    archived = {record.key for record in old}
    for path in archived_draft_paths:
        if key := draft_filename_key(path):
            archived.add(key)
    for draft in drafts:
        if draft.key in archived:
            refuse(draft.path, f"source id {draft.name} conflicts with an archived draft")

    numbers = {record.key: record.key[1][0] for record in tasks if len(record.key[1]) == 1}
    after = max((record.key[1][0] for record in [*tasks, *old] if len(record.key[1]) == 1), default=0)
    # Sort by numeric components so that e.g. TASK-1.10 follows TASK-1.2 and its children.
    nested = [record for record in tasks if len(record.key[1]) > 1]
    remapped = sorted(nested, key=lambda record: record.key[1]) + sorted(drafts, key=lambda record: record.key[1])
    for number, record in enumerate(remapped, after + 1):
        if number > LARGEST:
            refuse(record.path, "no import number is available above the highest source task number")
        numbers[record.key] = number

    milestones = [read_record(folder, path, milestone=True) for path in markdown_files(folder, "milestones")]
    unique_numbers(milestones)
    ordered = sorted([*tasks, *drafts], key=lambda record: numbers[record.key])
    milestone_ids = {record.key for record in milestones}
    issues = [issue(record, numbers, archived, args.include_drafts, milestone_ids) for record in ordered]
    output = json.dumps({"milestones": [milestone(record) for record in milestones], "issues": issues}, ensure_ascii=False, indent=1)
    omissions = ["order, change history, original assignment"]
    if old:
        omissions.append("archived/completed tasks " + ", ".join(record.name for record in old))
    if not args.include_drafts:
        omissions.append(f"{len(draft_paths)} drafts")
    if archived_draft_paths:
        omissions.append(f"{len(archived_draft_paths)} archived drafts")
    print("left out: " + "; ".join(omissions), file=sys.stderr)
    print(output)


if __name__ == "__main__":
    main()
