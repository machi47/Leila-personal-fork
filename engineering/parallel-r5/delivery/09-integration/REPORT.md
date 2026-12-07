# Lane 09 — reconstructed integration candidate

**State: ready for lane 10's independent Windows qualification, with explicit
exclusions. No R5 release has been published.** The candidate contains **106
ordered patches** and reconstructs to engine tree
`68f04360a4098fe02b9b28afc3e352e18d2d1402`.

Audio/async and descriptor fixes use the ordinary guarded production paths.
Completion-driven storage is integrated as an experimental, default-off path.
Native-half representation and semantic cache wiring are integrated; native-half
lowering remains disabled because its semantic and native prerequisites are
missing. Producer-fed heap runtime is excluded because lane 01 supplied no
production patch or descriptor adapter. These exclusions are part of the
candidate contract, not completed optimizations.

## Exact inputs and ownership

The campaign anchor is `74ab0c91b52e25231bab61e94c8d36bc3c43999f`; source baseline
is `ab1c98144a06a684cceb48fa603e9a0bfddbf852`. The unchanged 84-patch engine was
freshly reconstructed to `b0823df7f44df05c771124b520a733542162b979` before applying
any worker code. Repository instructions, protocol, campaign ownership and full
worker reports/failures were read.

All eight GitHub branch heads were resolved and retained without asking the
user for transcripts or patches. **Every incoming receipt was partial.** None
has been rewritten as ready. Namespaced delivery commits remain in normal merge
ancestry, and their files remain unchanged.

| Lane | Immutable GitHub input | Original state | Integration disposition |
| --- | --- | --- | --- |
| 01 producer heap | `98fa48a1c778b7704b5bf4ef12d8daf78fddf8e9` | partial | Reference/prototype retained; no runtime supplied, excluded |
| 02 descriptors | `63681a449f3eafc209570fae7d10992e3fe6981f` | partial | Three core patches integrated; strict native fixture repair |
| 03 native half | `4a0ef63f7502c50f4f0fa0e333efbd2481121918` | partial | Five core patches and real capability/cache attachment integrated; bounds/qualification repairs; lowering disabled |
| 04 storage | `1e45a78f6af30850109a9d6ba140d33b4e0108f3` | partial | Five core patches integrated; cancellation-accounting repair; default off |
| 05 audio/async | `21b0c1b8a09bdc27bb39f74003fb0fefd5a6da7b` | partial | Three core patches integrated; carry-pressure repair |
| 06 RAGE contracts | `cd0bdae10142877f7c4556416f2e7739d7b82444` | partial | Source contracts and executable fixtures consumed |
| 07 half contracts | `c2acff2375260ca9b11565cab2ce012239e1fa90` | partial | Arithmetic/eligibility oracles consumed; unresolved parity retained |
| 08 CNF contracts | `06b0f96fdc0eff69de78bff03ec371edb6b5e7d4` | partial | Producer/typed-view contracts consumed; no runtime inferred |

[`inputs.lock.json`](inputs.lock.json) records every commit, receipt hash, all
**114 file hashes/sizes/Git blobs**, dependency pins, original readiness and
original tested-tree fields, including their null values. The verifier checks
ancestry, complete changed-file inventories, exact namespaced ownership, every
payload hash and unchanged merged contents. It uses Git's actual patch parser in
both directions to inventory old and new rename/copy paths, then checks runtime
paths against campaign ownership and explicit attachment targets. Eight
adversarial validator tests cover tampering, incomplete inventories, wrong pins,
malformed paths/patches and cross-owner renames. Source-only receipt claims were
not treated as compilation or semantic acceptance.

## Integrated engine and bounded repairs

The real engine application order was **05 → 04 → 02 → 03**, followed by the
explicit native-half shared attachment. Lane 01 had zero runtime patches and zero
attachments, so nothing was applied for it. All **17 original core/attachment
patches** applied with actual `git am` against the reconstructed tree. They were
then exported as genuine `git format-patch` output under the global recipe.
Four additional integration repairs and one source/attribution documentation
commit bring the total to **84 + 22 = 106**. Earlier patches were not edited.

The [integration ledger](integration-ledger.json) maps each new numbered patch
to its original packet/hash or integration repair, exact touched files and
resulting tree.

### Audio carry and async ownership

The host-owned carry map replaces oversized carry writes into the guest overlap
area with a bounded **16-byte marker**. Generation, channel and consumption
checks survive copied markers and allocation reuse. The imported map could evict
an older accepted carry after its producer had suppressed decoder flush. That
would lose overlap when the later consumer cold-started. Patch 0102 preserves
accepted entries, refuses a new save at capacity so its flush fallback runs, and
retires records whose source allocation has been freed. New regressions compare
non-silent mono/stereo PCM tails exactly and exercise full-table pressure.

Async Begin admission and result consumption are linearized around the retained
call generation. Provider work remains outside shared map/state locks; callbacks
capture their queue/routine and retain the correct call while cleanup drains.
Retryable validation does not consume the result. The pump reuses PCM scratch and
releases/revalidates guards between bounded ring-block steps while keeping codec
state serialized and heap borrows owned.

Fully unlocked decode is excluded because no complete retained guest context
and input-replacement epoch contract was supplied. An arbitrary external
provider that completes solely through a reused raw address also cannot provide
the missing generation identity. Neither limitation is claimed solved.

### Descriptor lifetime and fed-heap boundary

Deferred work now belongs to its heap owner. Weak callbacks and lifetime/generation
gates refuse stale work before dereferencing a guest descriptor. Heap retirement
unregisters its owner before freeing storage. Slot/resource detachment is one
transaction, and actual resource retirement happens outside the allocator and
heap-registration locks. Detached bake leases preserve completion ordering;
only narrowly equivalent adjacent work is coalesced.

Some required native fixtures previously returned early when host/heap/list setup
failed. Patch 0104 makes setup failure explicit and adds MEMORY retirement to the
required selector set. All existing assertions remain. The public release API
still assumes valid allocation-owner calls; heap generation is not a new
per-allocation token against arbitrary stale releases after slot reuse.

There is **no supplied fed-heap consumer adapter to reconcile**. No guessed
substitute was installed into `descriptor/host.rs`. The existing typed-SRV
offset/extent/resource-owner path and baseline Shadow/CPU-write/queue behavior
are retained. `run.rs`, `play.rs` and `shadow.rs` are byte-identical to the frozen
engine. No subset of producer hooks can activate, and heap-5 CPU publications
are not reclassified. The complete hooks/snapshot/staging/Shadow/fence system is
missing production work, beyond a bounded integration repair.

### Completion-driven storage

The experimental path uses stable owned `OVERLAPPED`, source scratch, file,
request and staging owners. At most **16 admissions** span kernel I/O, retries,
ready sources, decoding and destination landing. Cancellation is not completion;
source completion only makes work ready. Existing decode reuse, remap handling,
successful-prefix publication and ordered final retirement remain in the real
scheduler. Unsupported modes and initialization/association refusal preserve
synchronous execution. Patch 0103 prevents canceled pre-decode jobs from being
reported as decoded destination/BCPack bytes, while retaining their occupied CPU
time. Request-level IOCP outcome counters use the existing five-second log.

`LEILA_DSTORAGE_IOCP=1` remains a process-start opt-in, **default off**. True pending
versus immediate completion, native submission faults, cancellation/drain parity
and retained-memory behavior need Windows execution. An unrecoverable dispatcher
or port fault deliberately retains uncertain kernel owners and can strand close;
this unresolved liveness cost is not concealed by the memory-safety policy.

### Half representation, capability and cache wiring

The engine represents real half types, raw constants, casts and serialization,
with a guarded packed ADD/MUL candidate. The selected D3D12 device is queried for
OPTIONS4 native precision and shader model. The same immutable semantic
configuration participates in ordinary, precompiled, linked/masked, single-flight
shader and PSO identities. The integration regression varies every configuration
field and six linked/masked variants through the actual key functions.

Patch 0105 repairs an unchecked optimizer type query that made malformed constant
or instruction IDs panic. It adds a standalone representation/DXIL fixture and
makes the chain test require the validator. The readback selector verifies the
actual adapter class, preventing a software run from being labeled hardware.
Status is attached to the existing shader evidence record.

**Production native-half lowering is disabled.** Capability is insufficient:
known guest MODE/program identity, full-domain raw NaN/exception and legacy parity,
reviewed device/driver/validator qualification and native-compile failure fallback
remain unresolved. There is no user/environment override that manufactures a
qualification. Existing FP32 remains FP32 and legacy half lowering remains selected.
Standalone translation/replay helpers retain the default-disabled configuration.
Shader source identity changes, so the existing automatic translator/preload
receipt flow can regenerate compatible prepared shaders. Old prepared files are
not promised unchanged compatibility.

## Executed evidence and measured limits

| Check | Actual result | Scope |
| --- | --- | --- |
| Immutable inputs | 8 inputs, 114 files, all hashes/ownership passed | Original partial states preserved |
| Baseline reconstruction | 84 patches, exact baseline tree | Actual production preparation script |
| Fresh candidate reconstruction | 106 patches, exact final tree, clean checkout | Fresh vendored base plus recipe; no private engine source used |
| Shader CPU suite | **375 passed**, 0 failed, 8 existing ignored, 1 explicitly filtered | No DXIL/GPU execution; unchanged exhaustive oracle not counted |
| Audio/async production-module fixture | **58 passed**, 0 failed/ignored/filtered | Actual audio/xasync source and codec; unrelated export/log adapters |
| Descriptor production helper | **8 passed** | Real helper, including generation/lease refusal cases |
| Descriptor component workloads | **35 assertion-checked repetitions** | Seven workloads × five; includes four concurrent producers |
| RAGE reference | 16 positive/adverse fixture pairs | Abstract model, not production/native acceptance |
| RAGE supplemental guards | 10 fixtures and seven adverse variants | Abstract model |
| CNF/typed-view checker | **83 checks passed** | Producer metadata and normalized model, not raw title ABI/GPU proof |
| Half oracle/eligibility | Exact committed counts reproduced; 32 eligibility + 20 absent-fact cases | Arithmetic NaN-class equality does not prove payload/exception parity |
| Input-validator regressions | **8 passed** | Actual Git parser, hashes and immutable inventory |
| Native-gate mock regressions | **22 passed**, zero native executions | Reject zero/incorrect counts, skips, failed/ambiguous summaries and invalid manifests |
| Windows-target bench/test check | **Passed**, 97.174 s | Full engine/GPU/HLE production and test bodies |
| Windows-target diagnostics/record check | **Passed**, 115.500 s | Full helper/engine feature configuration and test bodies |

Both Windows-target checks ran on final engine tree
`68f04360a4098fe02b9b28afc3e352e18d2d1402`, using Rust 1.98.1 on Linux,
`blake3/pure`, one Cargo job, and a disclosed mimalloc build-script/link override
because native MSVC tools were absent. **No Windows executable was linked or run.**
The normal native C/ASM dependency configuration remains unchanged in CI.

The full Linux HLE Cargo attempt failed on the existing Windows-only GPU import
surface. It is not a passing native/full-HLE result; the separate production
module fixture is explicitly limited. The immutable worker receipts also retain
their source-only, unexecuted and blocked attempts.

The descriptor benchmark retains an unfavorable control:

| Synthetic 64,000-record workload | Global queue reference | Production helper |
| --- | ---: | ---: |
| 64 heaps, median | 41.63 ms | 4.53 ms |
| One heap, median | 4.51 ms | 5.27 ms |
| One-heap peak additional allocation | 7,340,032 bytes | 9,412,816 bytes |

The reference reproduces the old global queue partition operation; both sides
include validation vectors and the Linux system allocator. The dense case is
slower and larger. The hot-slot case coalesces 64,000 admissions to one item;
four producers preserve exactly 5,333 noncanceled deliveries from 8,000 admissions.
These bounded component results are not Windows frame time or game FPS.

Raw evidence, exact commands, counts and source hashes are linked by
[`test-results.json`](test-results.json). Research cases were connected to actual
boundaries: generation-reused async blocks to the async tests; cancellation,
partial source, remap and ordered notification to the real IOCP fixtures;
retired heap/detached lease cases to descriptor tests; half bit patterns and
unknown MODE to translator fixtures. The IOCP native fixtures are still unrun.
The producer/typed-alias models cannot be promoted against an absent feed.

## Native gates and preserved workflow

The required R5 manifest contains **59 selectors covering exactly 68 tests**,
in addition to every prior required gate. It reuses the established compiled-once
harness, lists each selector, rejects zero/incorrect counts and ignored/setup-skipped
results, and requires one unambiguous successful harness summary. Four flaws in
the first gate implementation were found by independent mock tests and repaired.
Native result evidence is retained on failure; packaging requires the successful
R5 receipt. Hardware and WARP native-half activation suites remain separate while
production half lowering is excluded. Their availability/execution is unknown
here; neither is reported as passing.

All **76 launcher/performance-kit source files** are byte-identical to the
campaign anchor. Series X, 3840×2160 output, saved FSR/FG selections, existing
installation/saves, GUI-only Play, automatic shader preparation, approximately
15-minute reports, final/crash recovery and the **448 MiB** archive limit are
preserved. No GitHub token, automatic upload, heavy per-frame collector or game
asset modification is added. The source inventory contains no user game binary,
session archive, dump or installation files. No dependency or Cargo lockfile
change was needed. Source attribution is added in patch 0106 while earlier
licenses/notices and released-baseline metadata remain intact.

## Lane 10 handoff

Use the immutable lane-09 commit containing this report as the starting source.
The user has no Git/rebase/patch-assembly step. Independently validate the lock,
global hashes and fresh reconstruction, then execute the updated Windows workflow
with the ordinary native dependencies and strict DXIL/native test gates. Preserve
the recorded exclusions and saved GUI/report behavior. Native failure, missing
setup, timeout and unavailable optional GPU replay are distinct outcomes.

Lane 09 has not moved `performance/7900xt-4k`, built a new user EXE or published
a release. Lane 10 alone handles native qualification and publication. No Radeon
timing, game-route parity, cutscene-crash repair or 60-rendered/120-displayed result
has been established.
