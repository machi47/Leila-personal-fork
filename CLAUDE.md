# R6 persistent project instructions

These are standing owner instructions for the R6 hardware reconstruction effort. They supplement the active goal; they do not start a new task.

- Read [engineering/R6-HARDWARE-RECONSTRUCTION.md](engineering/R6-HARDWARE-RECONSTRUCTION.md) for the objective, [engineering/R6-PASSIVE-STEERING.md](engineering/R6-PASSIVE-STEERING.md) for continuous adversarial steering, and [engineering/R6-STATE.json](engineering/R6-STATE.json) for the last recorded engineering state. Reconcile the latter with actual local commits, builds and benchmarks; remote state can lag.
- At session start, after compaction, and at substantial implementation checkpoints (before choosing the next work item or declaring a milestone), check the remote fork for revised owner steering. Do not poll on every tool call.
- At those same checkpoints, review newly created **and updated** GitHub issues, including comments added to issues already read. Reading an issue once does not mark future comments as read. Use the previous checkpoint time/comment IDs to read only changes; record the latest checked steering commit and substantive instruction acknowledgments in the existing state/checkpoint. A new issue or comment is not evidence of receipt until acknowledged or acted on.
- Give distinct new implementation tasks their own issues, with the concrete patch or evidence and acceptance condition linked. Use issue #1 as the index and cross-link; do not create duplicate tasks for requests already implemented.
- The agent may be working in a separate reconstructed engine repository or a worktree, rather than this fork. In that case, run the following **read-only with respect to checked-out files** discovery commands against the fork checkout at `D:\Dev\Leila-personal-fork`, not against the reconstructed engine's origin:

```powershell
git -C D:\Dev\Leila-personal-fork fetch origin dev/r6-critical-path
git -C D:\Dev\Leila-personal-fork show FETCH_HEAD:CLAUDE.md
git -C D:\Dev\Leila-personal-fork show FETCH_HEAD:engineering/R6-PASSIVE-STEERING.md
git -C D:\Dev\Leila-personal-fork show FETCH_HEAD:engineering/R6-HARDWARE-RECONSTRUCTION.md
```

If the fork is checked out elsewhere, use its actual path. Do not reset, overwrite or automatically rebase dirty local development worktrees. Ingest the steering directly from the fetched objects; reconcile documentation-only commits before subsequent pushes using a non-destructive integration strategy. If the network is unavailable, continue using the most recently obtained instructions rather than idling.

**No owner-imposed time or token limit.** Preserve the included-subscription-only constraint, checkpoint at provider rate limits, and resume when available. Do not add paid credits. The previous twelve-hour cap is rescinded.

Continue the existing implementation. Do not respond with a replacement plan or a recital of these instructions. Do not treat a change in presentation, instrumentation or an existing configuration switch as architectural completion.
