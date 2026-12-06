# Texture dataflow: implemented change and Windows implementation queue

> Integration update, December 6: the full Windows-target engine type-check passed. Windows-specific shader tests also type-check. Target GPU execution and title validation remain open. See [current validation](../VALIDATION.md) for the integrated results.

Date: December 6, 2026. Target: Ryzen 7 7800X3D, RX 7900 XT 20 GB, 64 GB RAM,
Series X game profile and 3840×2160 output. This document covers source work;
it does not establish a measured game-frame improvement on that PC.

## Implemented in this change

The optional `LEILA_TEXTURE_DIRTY_MIPS=1` path uses the existing write journal
to retain CPU-detiled mip/slice destinations whose source allocation spans did
not change. The original refresh path copied the whole watched allocation and
detiled every retained subresource after any dirty-page notification.

The implementation still copies the **whole source allocation** and still
records the **same whole-subresource GPU uploads**. It reduces CPU detile work;
it does not yet claim reduced title-memory reads, GPU copy traffic, VRAM usage,
or a particular FPS improvement.

### Source anchors

| Location | Responsibility |
|---|---|
| `crates/leila-gpu/src/texture.rs::Staging::refresh_timed` | Chooses the existing whole path or the new dirty-page query, validates the mapping generation and clears stale cached content hashes. |
| `texture.rs::watched_spans` | Converts sorted absolute watched pages to clipped, merged relative byte spans; overflow or invalid ordering requests the whole path. |
| `texture.rs::Staging::detile_selected` | Updates selected CPU destinations and retains all others; reports success so failed refreshes are retried in full. |
| `crates/leila-formats/src/texture.rs::Layout::subresource_source_span` | Conservative allocation bounds for supported non-volume subresources. |
| `texture.rs::Layout::affected_subresources` in `leila-formats` | Maps dirty spans to destination indices in the caller's mip/slice order. |
| `crates/leila-formats/src/texture/refresh_tests.rs` | Differential comparison with full detile and independent address coverage. |
| `crates/leila-formats/examples/dirty_mip_bench.rs` | Alternating-order CPU benchmark including an identical whole source copy in both paths. |

### Correctness boundary

- The first refresh, an exact refresh, a mapping-generation change, failed
  refresh, unknown layout, GPU detile, on-demand/tiled-resource texture, volume
  texture, and unavailable watch coverage take the existing full path. The
  guarded/hash-only fallback branches remain unchanged.
- The fast path requires a successful full refresh for the same mapping
  generation. It checks the generation again after copying the source. A
  concurrent remap forces a full detile and prevents retention on the next run.
- A new host texture serial creates new staging state; no initialization proof
  is carried between distinct resource instances.
- Packed-tail mip levels share their full tail allocation block. A write to
  that block refreshes every retained tail level. Padding and coarsely tracked
  writes may select extra work; they cannot exclude a potentially changed mip.
- Existing `watch::writes_after` owns the read/reset behavior. Each texture has
  its own last-seen epoch. This change does not reset the operating-system write
  watch independently or consume another texture's notifications.
- Clearing `Last.hash` in the watched path prevents a pre-write digest from
  suppressing a later full hashed refresh. Otherwise, a sequence A → watched B
  → hashed A could retain B because the stale cached digest still described A.
- `DIRTY_MIPS` counters report partial refreshes, selected subresources,
  retained subresources, and retained linear destination bytes. Periodic log
  records explicitly state that source reads and GPU uploads remain whole.

The feature is off by default until the Windows validation below passes. Enable
it in the Windows agent's controlled launch with `--set LEILA_TEXTURE_DIRTY_MIPS=1`.
An inherited shell variable is insufficient when the GUI launcher strips
`LEILA_` variables. Verify the effective runtime argument/configuration in the log.

### Completed validation and limits

The complete portable `leila-formats` suite passed: **99 passed, 0 failed,
7 existing ignored**. The eight new tests cover non-XOR linear/standard/display
layouts, 1/2/4/8/16-byte elements, BC-sized blocks, arrays, packed tails,
nonzero first-mip destination ordering, repeated exact/4 KiB/64 KiB writes,
boundary overlaps and overflow fallback. They compare complete incremental
destinations—including untouched bytes and row padding—with full detile.

Two Windows-module tests additionally cover absolute watched-page clipping,
coalescing, shared boundary pages, invalid order and address overflow. Both
passed in a portable harness that extracts the exact helper and test source
and supplies the existing watch page-size constant. They were not executed on
Windows in this session. The modified Windows source parsed successfully; that
is not a Windows type-check or GPU validation.

Benchmark output and command transcripts are under
`leila-performance-evidence/dirty-mip-refresh/`. The benchmark runs on a shared
Linux AMD EPYC 9V74 host; it excludes Windows tracking, D3D12 submission and GPU
upload. Its speedup applies only to the measured copy-plus-detile workload.
Use `benchmark.json` for exact samples and final medians.

| Changed portion of the example texture | Full copy + full detile median | Full copy + selected detile median | Affected CPU-work speedup |
|---|---:|---:|---:|
| One tail page, selecting 5 of 10 mips | 2.139 ms | 0.580 ms | 3.69× |
| First mip, selecting 1 of 10 mips | 2.046 ms | 1.468 ms | 1.39× |
| All subresources dirty | 2.126 ms | 2.219 ms | 0.96× |

The source allocation is 11,272,192 bytes for 2048×1024 RGBA8 with ten mip
levels. Seven samples per case each perform sixteen refreshes, alternating
baseline/candidate execution order. All output checksums matched. Other work
shared the host, so treat these as isolated implementation evidence, not a
precise prediction for the target PC or a whole-frame speedup.

## Ordered implementation tasks

### TEX-01 — Validate and measure the implemented path on Windows

1. Build a baseline and candidate from the same restored source, compiler and
   driver. Keep the game, save and image-quality parameters identical.
2. Run the portable differential suite and the two Windows clipping tests.
3. Capture a repeatable stream-in route plus a stationary loaded scene with the
   flag off/on. Include a camera transition and alias/remap-heavy scene.
4. Record refresh CPU time, real-frame interval percentiles, `DIRTY_MIPS`,
   source-read bytes, upload bytes, per-frame mapping-generation changes and
   fallback reason counts. Compare screenshots and texture completeness.
5. If no partial cases occur, identify the actual branch taken before proposing
   a larger change. The optional GPU-detile and on-demand paths are excluded.

Acceptance: identical texture content, no new crashes or missing levels,
meaningful saved critical-path time and no material regression when most
subresources are dirty. Promote the default only after this evidence exists.

### TEX-02 — Use the journal's existing 4 KiB part information

`watch.rs::Journal::parts_since`, `parts_written`, and `part_runs` already retain
kernel-page portions within a 64 KiB page. Add an atomic journal projection that
returns changed parts relative to the texture's prior epoch, alongside the new
epoch, rather than issuing a second operating-system write-watch reset.

Fallback to all 16 parts when the journal lacks fine information. Convert the
part runs to byte spans through the same clipped-range planner. Test interleaved
askers, writes arriving after the observation cutoff, unknown/whole-page
notifications, partial buffers and mapping changes. Measure whether this selects
fewer subresources; packed tails intentionally remain conservative.

### TEX-03 — Copy only source spans needed by selected subresources

For an eligible partial refresh, obtain the conservative source span of every
selected subresource, sort/merge the spans and copy those intervals into the
same offset positions of the existing scratch buffer. The detiler must only
read selected subresources in that call; untouched scratch bytes are not a
persistent truth and must never be consumed accidentally.

This does not require retaining another whole tiled copy per texture. Before a
full fallback after a mapping change, re-copy the entire source; a partial
scratch snapshot cannot be passed to an unrestricted detile. Use checked offsets
and lengths, retain `copy_mapped`'s CPU-accessibility handling, and fall back when
coverage is too high or fragmentation makes individual reads slower.

Add counters for requested source bytes, copied source bytes, merged runs and
full-copy fallback reasons. Test full output parity with poisoned scratch bytes
outside selected intervals, mixed tails, overlapping aliases, unmapped pages,
and remapping between planning and copying.

### TEX-04 — Carry a refresh plan through to GPU upload recording

`texture.rs::record_upload` and `PreludeUpload::record` currently iterate all
footprints. Normal command recording may precede deferred texture refresh, so
reading a mutable "latest dirty mask" while recording is unsafe. Existing
prelude refresh/claim infrastructure is the useful starting point.

Introduce an immutable refresh result associated with resource serial, mapping
generation and submission identity. It must say whether the host destination
was initialized and exactly which mip/slice outputs changed. Carry that result
to the command recording that consumes it. First use, resource aliasing,
replacement storage and uncertain ownership require full initialization.

Retain required barriers and submission lifetime. Do not confuse a skipped CPU
detile with permission to omit a GPU copy when the host texture was newly
allocated or overwritten. Preserve correct D3D12 subresource numbering; current
`resource::read_from`/`base_level` deliberately avoid nonzero reduced-mip bases
for array resources. Test arrays and first-mip rebasing before expanding that
supported set.

Acceptance: read back the complete destination after interleaved partial
updates and compare with a full-upload reference, including untouched levels.
Report actual upload bytes and GPU copy timestamps, not only copy-call counts.

### TEX-05 — Extend selection to GPU detile only with explicit versioning

`gpudetile.rs::record` receives a job list and `Staging::record_detile` deduplicates
recording by submission. The current GPU path is intentionally excluded.

Retain a generation-associated raw source and filter GPU jobs using the same
complete subresource selection. Protect raw uploads and output storage until
the command lists consuming them finish. A recorded-submission integer alone
does not establish that a raw allocation can be overwritten for another frame.
Validate partial raw copies, mask updates, repeated/discarded submissions and
GPU consumers of prior contents before measuring overlap or bandwidth savings.

### TEX-06 — Replace global mapping invalidation with range generations

The current optimization conservatively falls back when **any** title mapping
generation changes. This can limit its benefit during streaming. Investigate a
per-allocation or interval generation inside the existing mapping/alias registry
instead of removing that guard.

Update generations on allocation, free, remap, alias reassignment and soft-page
materialization. Retain both backing identity and view identity; reusing an
address must not revive old staging validity. Query the same generation before
and after a source snapshot. Stress unrelated mappings concurrently with a
stable texture, and verify that only relevant mappings invalidate retention.

### TEX-07 — Preserve GPU ownership across texture aliases and consumers

Use existing `HOST_WRITTEN_AT`, `HOST_WRITTEN_PLACED`, `SEEDS`, host-copy serials,
and `gpu_owned` information. First instrument why an existing GPU result is
discarded or made CPU-visible. Do not build a second ownership registry without
reconciling these existing sources of truth.

A useful retained version identifies backing allocation, byte/subresource
coverage, producer queue and completion value, resource interpretation, and
CPU/GPU version. GPU consumers may reuse it only when their view is compatible;
CPU consumers still need visibility. Test overlapping placed resources, format
reinterpretation, a partial GPU write followed by a CPU read, read-modify-write,
and destruction while queued work still retains references.

The performance gate is fewer critical-path round trips and copies, measured
against the exact consumer dependency. Eliminating a wait is valid only after
the dependency is satisfied elsewhere.

### TEX-08 — Add a measured crossover policy and persistent-asset path

After the first seven tasks establish reliable costs, compare whole refresh,
selected-subresource refresh and GPU conversion by dirty coverage, selected
subresource count and run count. Store coarse measured thresholds per relevant
hardware/provider configuration; avoid benchmarking or hashing whole resources
on every frame to decide whether to save work.

For proven immutable assets, investigate a versioned host-ready cache keyed by
content and layout/conversion identity. Keep dynamic and aliased resources out
of that cache. Existing immutable XOR copy plans already eliminate address-plan
rebuilding and must not be presented as a new optimization. A cache may remove
repeated conversion only where its actual call count shows repeated work.

## Rules for the combined candidate

Keep each change separately selectable in the development build while shipping
one combined candidate for matched comparisons. Record equivalent image/gameplay
behavior separately from any intentional quality/workload changes. Do not sum
isolated speedup factors or convert retained byte counters directly into FPS.
The relevant result is critical-path milliseconds removed from the actual
7800X3D/7900 XT frame, together with stable long-frame behavior and correctness.
