# Verified examples

The [text tour](../walkthrough.md) owns the example replies. Keep a plain text route available when no media viewer is installed. No recording is part of the executable or loaded by an ordinary worker. The [comparison](../research/agent-orientation.md#executable-examples) explains the separate output, status, synchronization and effect checks.

## Replay

After `cargo build --locked`, use `scripts/walkthrough.sh` with Python 3, Git, mdrun and jq against the local build in disposable projects with their own data and identity. The existing `record` argument prepares a proposed change only after verifying the complete candidate. Report missing prerequisites, bad input, output differences, wrong status and a failed recording distinctly. Never silently accept a skipped check. A selected front page excerpt must stay synchronized with its reviewed source. An excerpt that still matches does not prove that the commands work.

For the refund example, use the synthetic PAY tracker and Anna as the worker. A successful claim must leave PAY-1 held. An attempt to finish it without the two checks fails with status 1 and preserves the claim and both outstanding checks. The corrected finish succeeds, stores both marks and leaves the issue in Review. Query the stored result before any later reviewer action. No network or provider is needed for this fixture.

## Recording

Use the same isolated initial issue and real CLI replies in a silent, fixed-size VHS terminal. Hide setup and identify the missing checks and their correction unambiguously. End on the stored Review result. Keep the text route accessible and document the capture command. `python3 -B scripts/record_handover.py` makes it with vhs, ttyd and ffmpeg from the local build. It takes the commands and the expected replies from the tour, and stores the picture only if the exit statuses, the stored issue after each step, the last frame and the files of the project agree. Repeat it when one of the three replies changes. Inspect normal playback, duration, legibility, frame bounds, file size and the absence of private data. A renderer belongs only to the optional recording procedure.

Measured on 2026-12-30: 24 seconds at 1,220 by 400 pixels, 59,731 bytes. The refusal stays for 6 seconds and all replies for the last 6. The [text of the tour](../walkthrough.md#finish) says the same. A recording changes no command or reply, so agents pay nothing for it.

## Picture of the screen

The front page shows [`trk tui`](screen.md) in one picture, because it is what a person sees most. `cargo test --test suite picture -- --ignored` draws [it](../media/screen.svg) again. The code of the screen fills it from a synthetic tracker, so it cannot show something that does not exist. SVG is text: 10 KB, sharp at any size, and a change of it is a small difference in Git. No check compares it, because a changed word on the screen should not need a new picture. Further pictures wait until the screen has settled (TRK-251).

## Checks

| ID | Evidence |
| --- | --- |
| EX-01 | A fresh replay checks output, expected refusal and recovery, state and both marks. A changed status with unchanged text, absent prerequisite, stale excerpt or malformed selected input fails explicitly. No worker calls or reply changes. |
| EX-02 | A failed recording leaves every reviewed source unchanged. Validate the complete candidate before replacement. Show its diff and demonstrate repeatable verification. |
| EX-03 | Recording and independent fixture checks agree on genuine replies, one claim, one deliberate refusal and a corrected handover. Use only disposable data and controlled identities. |
| EX-04 | Check the result at normal speed and the final Review frame. Document measured size and text equivalent. No media or renderer in the runtime or routine checks. |
