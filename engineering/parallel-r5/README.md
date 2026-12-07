# Ten-chat Leila engineering campaign

Prepared 7 December 2026. **These are complete assignments and an integration contract, not newly implemented runtime optimizations.** Your currently published 84-patch EXE remains the baseline for the first gameplay report.

## What to paste, and when

For short copy-ready messages, use [PASTE-PROMPTS.md](PASTE-PROMPTS.md). Alternatively, open each linked prompt, copy its full contents into a separate chat with GitHub access, and let that chat own the assignment through completion. Each prompt includes the repository, baseline, branch, source ownership, implementation tasks and handoff requirements. You do not need to add earlier conversation history.

1. **First group:** 02, 04, 05, 06, 07, 08. Submit these six concurrently.
2. **Second group:** after the first group has committed its final handoffs, submit 01 and 03 concurrently. They consume the research contracts through GitHub.
3. **Third:** after all eight worker handoffs exist, submit 09. It combines the actual code and resolves shared wiring.
4. **Fourth:** after 09 reports candidate-ready, submit 10. It verifies, builds and publishes the GUI EXE.

Readiness is a completed GitHub handoff, not an estimated number of minutes. If an agent gets interrupted, resume that same chat and branch. If a packet reports partial/blocked, it must describe the exact gap; the integrator may finish a bounded fix or ship independently valid components without pretending the missing component is done.

| Prompt | Assignment | Wave | Dependencies |
| --- | --- | --- | --- |
| 01 | [Producer-announced GPU heap](prompts/01-producer-heap.md) | 2 | 02, 06, 08 |
| 02 | [Descriptor lifetime and deferred work](prompts/02-descriptor-lifetimes.md) | 1 | None |
| 03 | [Native half shader execution](prompts/03-native-half.md) | 2 | 07 |
| 04 | [Completion-driven storage reads](prompts/04-storage-io.md) | 1 | None |
| 05 | [Audio carry and async operation ownership](prompts/05-audio-async.md) | 1 | None |
| 06 | [RAGE streaming, memory and VM contract research](prompts/06-rage-streaming.md) | 1 | None |
| 07 | [RDNA3 rendering and shader semantic research](prompts/07-rdna-contracts.md) | 1 | None |
| 08 | [CNF/LARP mechanism and producer contract audit](prompts/08-cnf-delta.md) | 1 | None |
| 09 | [Integrate the eight isolated work packages](prompts/09-integration.md) | 3 | 01, 02, 03, 04, 05, 06, 07, 08 |
| 10 | [Independent qualification and GUI release](prompts/10-release.md) | 4 | 09 |

## Why this avoids user-managed rebasing

Five code owners have disjoint production paths; three research owners produce executable fixtures and contracts. Workers commit only their own delivery directory and export engine patches there. They do not touch the shared patch manifest, pipeline defaults, release workflow or root docs. One integration owner applies/renumbers the final patches and resolves the few explicitly identified shared seams. One final owner publishes.

GitHub is the shared handoff system, so the chats do not have to communicate directly and you do not need to paste one chat's long answer into another. Each final receipt names exactly what was built/tested and what remains unsupported. Ownership prevents most textual conflicts; integration still has to prove combined runtime correctness.

## What is new versus already shipped

The [source audit](SOURCE-AUDIT.md) records the concrete remaining paths. Full CNF producer-fed heap is not yet integrated. LARP v1.2.3 is newer than our earlier comparison; its release is NVIDIA/Windows, and AMD guidance remains v1.2.1. The current Leila carry code still has the large guest-buffer write pattern addressed by upstream PR722. Descriptor delayed-work lifetime identity, native-half emission and completion-driven source I/O are additional concrete packages.

The [protocol](PROTOCOL.md) and [machine-readable campaign](campaign.json) preserve baseline identity, ownership, patch transport, failure semantics and final qualification. Research about RAGE/GTA V/RDR2 supplies hypotheses and counterexamples; it does not establish GTA VI internals by assumption.

## Performance acceptance

The target remains your 7800X3D / RX7900XT /64GB system at Series X /4K output with saved FSR settings. Five changes do not imply five additive FPS gains. The tasks aim to eliminate repeated work, improve useful concurrency, reduce shader expansion and fix ownership hazards. Each reports exactly what is active and what was measured. Your first automatic ZIP is the evidence for real workload frequency and the next qualification pass.

Current baseline download: https://github.com/machi47/Leila-personal-fork/releases/download/performance-6e87875f4695/leila.exe .
