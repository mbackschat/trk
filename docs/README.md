# Documentation

| Question | Read |
| --- | --- |
| What are we building, and for whom? | [Product](PRODUCT.md) |
| How can the checkout move or the format change without losing work? | [Keeping existing work](continuity.md) |
| How can I read help offline? | [Guide commands](specs/cli.md#offline-guides) |
| How can I retry a plan after losing a reply? | [Create independent issues together](guides/plans.md#retry) |
| Which settings are there, and what holds without them? | [Settings](settings.md) |
| Can I keep SQLite on the host? | [Docker cookbook](cookbook.md#docker) |
| How do I tell bugs, features and chores apart? | [Kinds of issues](cookbook.md#kinds) |
| How do I import Backlog.md? | [Backlog.md recipe](cookbook.md#backlog) |
| How do I plan a Linear migration? | [Linear recipe](cookbook.md#linear) |
| How is a release or Homebrew formula built and checked? | [Archives and Homebrew](packaging.md) |
| What has run on Linux? | [Linux and container evidence](research/linux.md) |
| What does it look like in use? | [A day with trk](walkthrough.md), with real replies |
| When should I use one tracker or several? | [Team work, personal notes and experiments](multiple-trackers.md) |
| How do I combine it with `jq` and other tools? | [trk in scripts](scripts.md), with real replies |
| How do agents work with it, and what do people decide? | [Workflows](specs/workflows.md) |
| How must it behave? | [Specifications](specs/README.md) |
| How do we evaluate agent cost in a design or review? | [Token and tool-call checks](specs/budgets.md#design-and-review) |
| Where should I record problems and ideas from real work? | [Feedback log](feedback.md) |
| What is the current storage format? | [Format 3](specs/format.md) and [earlier versions](specs/formats/README.md) |
| What have we learned from using the tracker? | [Measurements](research/field-notes.md) and [approved designs](proposals/README.md#decisions) |
| How does a proposal become working software? | [Proposal decisions, issues and retirement](proposals/README.md) |
| How could an agent confirm a note before leaving a machine? | [Confirmed and pending changes](specs/storage.md#confirmed-and-pending) |
| Can a solo tracker travel with the code? | [Folder backend](specs/folder-backend.md) |
| What did the delivery, branch and migration probes show? | [Local tracking research and reviews](research/local-tracking.md) |
| How is it built, and why? | [Architecture](architecture.md) |
| How do we test with real agents? | [Tests with real agents](agent-tests.md) |
| What must an agent's sandbox allow? | [Agent sandboxes](research/agent-sandboxes.md), dated research |
| Could Codex CLI and OpenCode show the current issues and count tokens? | [Research on both](research/codex-opencode.md), dated |
| What do agents read before they can work, and what helps after an error? | [Agent orientation](research/agent-orientation.md), dated research |
| How can a team keep a separate Git tracker and still read issues in the checkout? | [Git placement and attachment storage](research/git-placement.md) |
| How can a project upgrade without losing issues or interrupted commands? | [Upgrade safety and client compatibility](research/upgrade-safety.md) |
| Which libraries could a terminal or browser view use, and what do they cost? | [Libraries for interactive views](research/interactive-libraries.md), dated research |
| How do issues, components, teams and agent runs belong together? | [Components, responsibility and questions](research/components-and-workflows.md), dated research |
| What can trk do with an issue, and what is missing? | [Issue capabilities](research/issue-capabilities.md) |
| What does trk cost agents and which gaps already have issues? | [Usage evidence and backlog review](research/tracker-review.md) |
| How do coding agents contribute? | [Contributor instructions](../CLAUDE.md) |
