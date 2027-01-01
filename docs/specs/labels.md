# Project labels

Labels classify an issue. A label group can represent components, risk or another project-defined dimension. That changes how values can be assigned and discovered. It gives no authority to claim, own, delegate, verify or publish work. Only one thing can depend on it: a person can say that [only people accept](#what-only-a-person-accepts) the issues with a label.

## Define the vocabulary

| Command | Effect |
| --- | --- |
| `trk label database cli` | Add ordinary labels. Existing assignments are unchanged. |
| `trk label --group Component database cli` | Put existing labels into a label group. Default to multiple selections. |
| `trk label --group Risk Low Medium High` | Create a label group with new values. Default to a single selection. |
| `trk label --group Component --mode multi web-app` | Set a mode explicitly and add a value. |
| `trk label --group Risk --mode single` | Change the rule for an existing label group. |
| `trk label` or `trk label --json` | Read allowed values, label groups and selection rules together. |

Use one level, up to 250 children per label group, and distinct names throughout the tracker. Match names without regard to case or surrounding whitespace. Punctuation such as a colon is literal. Commas separate values on assignment and cannot appear inside names. A new label group containing even one existing flat label defaults to multiple choices. Adding more children retains the existing mode. Refuse an incompatible change in one reply with the affected issue count, including closed issues. Keep existing issue histories intact. Decline a change that would require choosing between earlier assignments.

[Compatible older trackers](trackers.md#checking-an-upgrade) retain flat labels. A label group requires a writer that understands its constraints. Keep these rules inside the [required tracker policy](storage.md#upgrades-across-clients) so earlier clients cannot publish changes ignoring them.

## Change the vocabulary

| Command | Effect |
| --- | --- |
| `trk label database --rename storage` | Another name for a label or a label group. Its issues keep it, and `database` still finds it. |
| `trk label storage --description "What survives a restart"` | Say what it stands for. `trk label` prints it. |
| `trk label storage --archive`, `--restore` | No further issue gets it. Those that have it keep it, and filters find them. An archived label group closes all its labels. |
| `trk label legacy --merge-into storage` | Preview: how many issues would get the other label instead. |
| `trk label legacy --delete` | Preview: how many issues would lose it, and how many have no label then. |
| `… --apply 3f9c21ab04de` | Do what the preview with this approval has shown. |

The first three rows can be one command, and anybody can take them back. An issue holds the name with which a label was created. A rename therefore changes one record and no issue: histories, times and claims that go on meanwhile are untouched. An earlier name belongs to its label for good and cannot be given to another one.

Merging and deleting change closed issues too and cannot be undone, so only a person can apply them. The approval stands for exactly the assignments of the preview. If one has changed since, look again. The preview names every obstacle: issues that would get two labels of a single-choice label group, and runs that have selected their work by this label. It also names the [saved views](finding.md) that mention it. Afterwards a filter, view or assignment with the retired name is refused and names the successor. It is never replaced by itself, because that could select more than somebody has meant. The history of each issue keeps what it had. A label group ends with its last label.

**Limits.** A label belongs to one tracker and is not inherited or shared between trackers. It cannot move from one label group to another: create a new label there and merge the old one into it. The history of an issue and the [files for people](cli.md#issues-as-files) show the name with which a label was created. The first change of this kind makes the tracker unreadable for versions of `trk` without it, because they would assign archived labels.

## What only a person accepts

In many projects agents finish most work on their own, and some of it needs a person: a measurement, a release, a decision. A [review of everything](issues.md#accepting-work) would hold up the rest. So a person marks a label:

```sh
trk label gate --accepted-by person
```

1. An agent cannot move an issue with this label to Done or Merging, and not a batch with such a part either. This holds for every command, for plans, imports into existing issues and undoing. The refusal names the label.
2. Its handover with `trk finish` works as always and ends in Review, also in a project whose finished work goes to Merging. What a person has moved to Merging can then be completed by anybody.
3. Anybody can give an issue this label. Only a person takes it away, and only a person changes the mark: `--accepted-by anyone` ends it.
4. An agent can still cancel such an issue or close it as a duplicate, because that says that the work is not done.
5. `trk label` shows `gate (accepted by a person)`, and `--json` has `accepted_by` in the details. As with every rule about labels, a version of `trk` without it refuses to write to the tracker.

Everything without such a label is accepted by an agent in one call with its evidence, as before. That costs no call and no further text.

## Assign labels

The following operations concern PAY-7 in a project using the vocabulary above.

| Command | Result |
| --- | --- |
| `trk new "Store request metadata" --label database,cli,Low` | Store two components and one risk. |
| `trk set 7 --label High` | Replace Low with High while retaining both components. |
| `trk set 7 --not-label cli` | Remove the CLI assignment only. |
| `trk set 7 --labels cli,High` | Replace the whole assignment with exactly these labels. |
| `trk set 7 --labels ''` | Explicitly clear all labels. |
| `trk show 7 --json labels,label_groups` | Return the flat list and a map from label group to values. |
| `trk ls --label Component` | Match any assigned child of the label group. |

A label group definition confirms its resulting mode and size. The JSON vocabulary contains a `free` array and a `label_groups` object keyed by name, each with a `mode` and `labels` array. The issue's `label_groups` omits label groups with no assigned values.

Only leaf labels can be assigned. Multiple requested values from one single-choice label group are an error. Replacing the list cannot be combined with additions or removals. For ordinary and multiple-choice labels removal wins over adding the same name. Within one exclusive label group refuse adding and removing the same value. A refusal leaves all issues and fields unchanged. The same rules apply to [linked creation](creation.md), [import](trackers.md#import) and the [interactive editor](cli.md#editing-texts). When choices from label groups are made, show the resulting assignment in the same reply. Plain flat commands retain their short replies. Use the same names for [specialist selection](selection.md).

## Concurrent choices

When a command first evaluates a label change, keep its original view of the affected single-choice label groups through contention and recovery. An interactive editor uses the choices it opened. If another writer has chosen a different sibling or disputed a clear, show the issue, label group and current choice. After the conflict has reached the caller, a deliberate repeat starts from the updated state. Preserve the earlier comparison when the conflict reply is lost. In a saved draft, choose the intended values and remove the `# Resolve` line. A choice already equal to the intended result is harmless. Independent tag additions and changes in other label groups can proceed. A whole-list replacement must also protect independent changes since its original view. If a mode change would turn an addition into a replacement or the reverse, ask the writer to confirm the new choice with a fresh edit. Replaying a definition after losing a reply must leave a later mode change in place. A JSON retry returns the current vocabulary. The [research](../research/components-and-workflows.md#where-an-exclusive-label-can-be-lost) records the cases behind this rule.

## Checks

| Check | Observable result |
| --- | --- |
| LG-01 | Discover free values and one-level label groups, defaults, capacity and allowed assignments in one read. Preserve existing labels including punctuation. Refuse an ambiguous hierarchy or an invalid conversion with affected counts. Protect old clients with the required policy. |
| LG-02 | Create, update, replace, clear, filter and claim by a child or label group. Return effective assignments and preserve label history. Reject assigning a label group or requesting multiple exclusive choices. A rejected whole-list change leaves other fields and targets intact. |
| LG-03 | Apply the same selection constraints to linked plans, imports and interactive edits. Report all requested independent plan problems. Do not invent a free tag that shadows a label group. |
| LG-04 | Two editors choosing different siblings, or a contested removal, cannot silently overwrite one another. Keep the draft and preserve independent edits. Protect a stale or restarted attempt, including a target discovered during refresh. Identify each disputed target and label group in the same delivered refusal before accepting a deliberate repeat. An accepted write with a lost reply recovers without reapplying it. A restart without its original comparison must never authorize replacement or removal. |
| LG-05 | A rename or a description changes no issue, its history or its revision. Earlier names find, claim, assign and compare as before, and nobody else can take them. A claim whose reply was lost recovers although its label has another name now. |
| LG-06 | An archived label or label group is refused for every further issue, also in plans and imports, and stays assigned, findable and removable where it is. |
| LG-08 | Only a person accepts an issue with a marked label, takes the label away or changes the mark, whatever command, plan or batch is used. Its handover ends in Review. Everything else stays as it was. |
| LG-07 | Merging and deleting show their effect first and change nothing. Only a person applies them, once, and only for the assignments that were shown. Conflicting choices and active selections prevent it. A retired name is refused everywhere and never widens a selection, also for a clone that has not seen it yet. |
