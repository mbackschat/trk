"""Generate section-one manuals from a candidate executable (PK-01)."""

import json
import os
import re
import shlex
import subprocess
import tempfile
import textwrap
from pathlib import Path


METADATA = Path(__file__).with_suffix(".json")
COMMAND = r"[a-z][a-z0-9-]*"
PRIVATE_COMMANDS = {"record", "spent"}
MAIN_GUIDE = ("tour", "the-agent-takes-an-issue")
MANUAL_DATE = "2026-12-29"


def _command(binary, directory, *args):
    result = subprocess.run(
        [binary, *args], cwd=directory, env={"HOME": str(directory), "PATH": os.defpath, "LC_ALL": "C"},
        stdin=subprocess.DEVNULL, capture_output=True, encoding="utf-8", timeout=10,
    )
    if result.returncode or result.stderr:
        invocation = shlex.join(("trk", *args))
        raise ValueError(f"{invocation} failed ({result.returncode}): {(result.stderr or result.stdout).strip()}")
    return result.stdout


def inventory(help_text):
    # Groups of rows, each below a heading. The example above them begins with a prompt and has no heading.
    _, found, rows = help_text.partition("\nWork on an issue:\n")
    if not found or not rows.startswith("  "):
        raise ValueError("trk help has no recognized command listing")

    # The long help puts guide in the header.
    names = []
    for row in rows.partition("\n\nInstead of")[0].splitlines():
        if not row.startswith("  "):
            if row and not re.fullmatch(r"[A-Z][a-z]+(?: [a-z]+)*:", row):
                raise ValueError(f"unrecognized command listing row: {row}")
            continue
        if row.startswith("   "):
            continue
        entries, _, _ = row[2:].partition("  ")
        for entry in entries.split(", "):
            parsed = re.fullmatch(rf'({COMMAND})(?: (?:[A-Z]+(?:\.\.\.)?|\[[A-Za-z]+\]|"[a-z]+"))*', entry)
            if not parsed:
                raise ValueError(f"unrecognized command listing entry: {entry}")
            names.append(parsed[1])
    if "guide" not in names:
        names.append("guide")
    private = PRIVATE_COMMANDS.intersection(names)
    if private:
        raise ValueError(f"private command in public help: {', '.join(sorted(private))}")
    if len(set(names)) != len(names):
        raise ValueError("duplicate command in public help")
    return names


def _entries(block, indent):
    entries = []
    paragraph_break = False
    for line in block.splitlines():
        if not line.strip():
            paragraph_break = True
            continue
        content = line.lstrip()
        if not line.startswith(" "):
            break
        if len(line) - len(content) in indent:
            label, _, detail = content.partition("  ")
            entries.append((label, detail.strip()))
        elif entries:
            label, detail = entries[-1]
            separator = "\n" if paragraph_break or content.startswith("- ") else " "
            entries[-1] = (label, separator.join(part for part in (detail, " ".join(content.split())) if part))
        else:
            raise ValueError(f"unrecognized help entry: {content}")
        paragraph_break = False
    return entries


def _help(name, text):
    summary, found, tail = text.partition("\n\nUsage: ")
    usage, _, body = tail.partition("\n\n")
    if not found or not summary or usage.split()[:2] != ["trk", name] or "\n" in usage:
        raise ValueError(f"trk {name} has no matching Usage line")
    arguments, found, option_text = body.partition("Options:\n")
    if not found or (arguments and not arguments.startswith("Arguments:\n")):
        raise ValueError(f"trk {name} has no recognized Options section")
    options = _entries(option_text, (2, 6))
    if not any("--help" in label for label, _ in options):
        raise ValueError(f"trk {name} has no help option")
    return summary, usage, _entries(arguments.removeprefix("Arguments:\n"), (2,)), options


def _validate_example(name, args, options):
    flags = {flag for label, _ in options for flag in re.findall(r"(?:^|, )(-[a-zA-Z]|--[a-z][a-z0-9-]*)(?=[\s\[,]|$)", label)}
    for arg in args:
        if arg == "--":
            break
        if arg.startswith("-") and arg != "-" and arg.split("=", 1)[0] not in flags:
            raise ValueError(f"trk {name} example uses an option absent from help: {arg}")


def _roff(value, *, fill=False):
    # Roff interprets backslashes everywhere and a leading dot or apostrophe as a request.
    escaped = value.replace("\\", r"\e").replace("-", r"\-")
    lines = textwrap.wrap(escaped, 78, break_long_words=False, break_on_hyphens=False) if fill else escaped.split("\n")
    return "\n".join(r"\&" + line if line.startswith((".", "'")) else line for line in lines)


def _header(name, summary):
    title = _roff(name.split(", ", 1)[0].upper())
    return [f'.TH "{title}" 1 "{MANUAL_DATE}" "trk" "User Commands"',
            ".SH NAME", _roff(f"{name} - {summary}", fill=True)]


def _literal(section, args):
    return [f'.SH "{section}"', ".nf", _roff(shlex.join(args)), ".fi"]


def _table(section, entries):
    lines = [f'.SH "{section}"']
    for label, detail in entries:
        lines += [".TP", rf"\fB{_roff(label)}\fR"]
        if detail:
            lines.append("\n.br\n".join(_roff(paragraph, fill=True) for paragraph in detail.splitlines()))
    return lines


def _page(name, meta, help_sections):
    summary, usage, arguments, options = help_sections
    primary = f"trk-{name}"
    names = ", ".join([primary, *(f"trk-{alias}" for alias in meta.get("aliases", []))])
    lines = _header(names, summary)
    lines += [".SH SYNOPSIS", _roff(usage), ".SH DESCRIPTION", _roff(meta["effect"], fill=True)]
    if arguments:
        lines += _table("ARGUMENTS", arguments)
    lines += _table("OPTIONS", options)
    lines += _literal("EXAMPLE", ("trk", name, *meta["args"]))
    lines += _literal("OFFLINE GUIDE", ("trk", "guide", meta["guide"][0], "--section", meta["guide"][1]))
    lines += ['.SH "SEE ALSO"', ".BR trk (1)"]
    return "\n".join(lines) + "\n"


def _main(names):
    source = Path(__file__).resolve().parents[1] / "docs/man/trk.1"
    lines = [source.read_text(encoding="utf-8").rstrip(), '.SH "SEE ALSO"']
    for index, name in enumerate(sorted(names), 1):
        lines.append(f".BR {_roff(f'trk-{name}')} (1)" + ("," if index < len(names) else ""))
    return "\n".join(lines) + "\n"


def _guide(binary, directory, topic, section):
    reply = _command(binary, directory, "guide", topic, "--section", section)
    heading = reply.partition("\n")[0].removeprefix("## ").strip()
    section_id = "".join(c for c in heading if c.isalnum() or c in " -_").lower().replace(" ", "-")
    if not reply.startswith("## ") or section_id != section:
        raise ValueError(f"trk guide {topic} --section {section} did not return that section")


def manuals(binary: Path) -> dict[str, bytes]:
    """Return the complete UTF-8 manual inventory for this candidate."""
    binary = binary.resolve(strict=True)
    metadata = json.loads(METADATA.read_text(encoding="utf-8"))
    pages = {}
    with tempfile.TemporaryDirectory(prefix="trk-manuals-") as temp:
        directory = Path(temp)
        names = inventory(_command(binary, directory, "--help"))
        missing, extra = set(names) - metadata.keys(), metadata.keys() - set(names)
        if missing or extra:
            raise ValueError(f"manual metadata differs from public help (missing: {', '.join(sorted(missing))}; extra: {', '.join(sorted(extra))})")
        guides = {MAIN_GUIDE}
        aliases = set()
        for name in names:
            meta = metadata[name]
            sections = _help(name, _command(binary, directory, name, "--help"))
            _validate_example(name, meta["args"], sections[-1])
            for alias in meta.get("aliases", []):
                if not re.fullmatch(COMMAND, alias) or alias in names or alias in PRIVATE_COMMANDS or alias in aliases:
                    raise ValueError(f"invalid manual alias for {name}: {alias}")
                _help(name, _command(binary, directory, alias, "--help"))
                aliases.add(alias)
            guides.add(tuple(meta["guide"]))
            pages[f"trk-{name}.1"] = _page(name, meta, sections).encode("utf-8")
        for topic, section in sorted(guides):
            _guide(binary, directory, topic, section)
    return {"trk.1": _main(names).encode("utf-8"), **pages}
