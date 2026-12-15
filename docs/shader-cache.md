# Shader cache and updates

Why a first start after an update could translate every shader again, which releases did it, and
how the key works since 1.7.6.

## What is cached

- **Translations** (`clancy-gpu/src/shader_cache.rs`): each console shader container translated
  to DXIL, keyed by the container's own hash and by the translator's key (below).
- **Pipelines** (`clancy-gpu/src/pipeline/blobs.rs`): each host pipeline's compiled blob, keyed by
  everything its description holds, the translated code included. A translation that comes out
  byte for byte the same finds its pipeline again; the driver refuses blobs of another driver
  version (a driver update compiles them again whatever Clancy does).

## The problem until 1.7.5: the key was the translator's source text

`build()` hashes the full text of every translator source (`clancy_shader::sources()`, over 30
files) and of `shader_cache.rs` itself, plus the host's settings and switches. Any edit to any of
those files, even one that changes no translation (a comment, a new `pub mod` line, code behind a
switch that is off), gives every one of the game's ~6,000 shaders a new key: every player
translates them all again at the first start after the update. Files in `SCOPED_*`
(`clancy-shader/src/lib.rs`) only key the programs that use them, and `aux_sources()` none.

Pipelines already compiled are usually reused afterwards (same translated code, same blob), so
the cost is mostly processor time; it still reads to players as "everything loads again".

| Release | Translator key changed | Why |
| --- | --- | --- |
| 1.7.2 | no | |
| 1.7.3 | yes, needed | the makeup fix changed `lower.rs` |
| 1.7.4 | no | |
| 1.7.5 | yes, not needed | opacity micromaps added lines to `emit/mod.rs` and `shader_cache.rs` that change no translation with them off; the launcher's first-start notice (`play::SHADERS`) was not raised, so players were not told |

## How the key works now (1.7.6)

A translation's key holds the container, the rules by hash that apply to its program, the host's
wave mode and the diagnostics mark as before, and the translator's part, which is one of two:

- **By epoch, where the release check's manifest holds.** The manifest
  (`crates/clancy-shader/translation/manifest.txt`, embedded in the executable by
  `clancy-shader/src/emit/key.rs`) says which translator sources it was made for (a digest of
  every source of `clancy-shader`: core, scoped and auxiliary), which host profiles it translated
  for (each by the digest of its settings, `key::host_settings`), and every program of the corpus
  with the epoch at which its output last changed (no epoch: 0, unchanged since the baseline).
  Where the manifest is for this build's sources, the host's settings are one of its profiles and
  the program is listed, the translator's part is the digest of the series' baseline, the host's
  settings, the cache entries' `FORMAT` (`shader_cache.rs`) and the program's epoch. The rules'
  part then leaves out the scoped sources' text (`rules_for_versioned`): the check translated
  with them.
- **By the sources, anywhere else** (a build the check was not run for, a host whose settings no
  profile has, a program outside the corpus): the text of `clancy_shader::sources()`, `FORMAT`
  and the host's settings, as before 1.7.6. A change no run checked never serves an old
  translation.

`shader_cache.rs`'s own text is in neither: its entries' encoding has `FORMAT`, raised when
`encode`/`decode` change.

The host's settings (`key::host_settings`) are everything a translation reads that differs
between hosts or runs: the wave size the device reports (32, 64 or other), AMD, RDNA 2,
NVIDIA, Wine, the view heap's two limits, single return, the NVIDIA float forms, the defaults
that follow from those (BVH fences, first-lane heap indices, live quads, loop exits, join
edges, non-uniform programs, no-live-quads programs, micromaps), the clean-up passes, the loop
limit, the diagnostics build, and the raw value of every switch in `clancy_shader::SWITCHES`.
**A new input of the translation must be added there**, or a host the check did not stand in
for would share keys with one it did. The first translation of a run logs which key it uses
(`shader cache: translations keyed by ...`) and, where no profile matched, the host's settings.

### Profiles

`clancy shader-manifest` stands in for these hosts by telling the translator what the layer
tells it on such a card (`apps/clancy/src/shader_manifest.rs`, `PROFILES`):

| Profile | Wave | Vendor | View heap | Measured |
| --- | --- | --- | --- | --- |
| `amd` | 64 | AMD | 2,097,152 | RX 7900 XT log: `wave lanes min=32 max=64`, `hold 2097152 views` |
| `amd-rdna2` | 64 | AMD, RDNA 2 | 2,097,152 | not on a card: the view heap size is assumed as on RDNA 3 |
| `nvidia` | 32 | NVIDIA | 1,000,000 | the heap cap of NVIDIA's driver (`descriptor/host.rs`) |
| `intel` | 32 | other | 1,000,000 | not measured: a guess at Arc |

A profile that does not match a real card is harmless: those hosts key on the sources. Wine
and Proton hosts are not stood in for (the translator reads Wine once per process); they key
on the sources, as do runs with any translator switch set and diagnostics builds.

## In the launcher (1.8.5)

**Support > Shader cache** measures the cache folder on a thread of its own and splits it into this version and the old ones: compiled pipelines are kept per card and driver (`pipelines\blobs-windows-v1-<card>-<driver>-<mode>`), so after a driver update the old driver's folder is never read again. The folder written last is the one in use; **Delete old** removes the others, **Clear** empties everything. Past 3 GB of old folders the launcher offers their removal once at its start (declined, again only after 2 GB more). The graphics driver's own shader caches (AMD `DxcCache` and `DxCache`, NVIDIA `DXCache` under `%LOCALAPPDATA%`) are shown too, with a Clear that keeps files in use.

## Release step

After the last change to `crates/clancy-shader` of the release, before tagging:

1. `cargo build --locked --release -p clancy`
2. `target\release\clancy.exe shader-manifest --check` from the repository's root (the game
   directory from `CLANCY_GAME_DIR`, or give its path; no `CLANCY_` translator switch set). It
   translates the whole corpus (~26,800 containers) for every profile, twice with `--check`,
   compares each program's output with `crates/clancy-shader/translation/<profile>.digests`, gives
   every program whose output changed in any profile (or that is new to the corpus) the next
   epoch, and writes `manifest.txt` and the digests. On a 20-thread machine (10 December 2026):
   55 s to read the corpus (25,985 containers, 231 MB), then one pass of 76 s for `amd`, 79 s for
   `amd-rdna2` and 163 s each for `nvidia` and `intel`: about 17 minutes with `--check`, 9 without.
3. Build again (the executable embeds the manifest) and commit `manifest.txt` and the
   `.digests` files with the release.

The first run (no manifest yet) is the baseline: every program at epoch 0. A run that finds no
output changed keeps the epoch, and the release keeps every translation on the checked hosts.
`clancy shader-key` prints the key in use (`key manifest <baseline>.<epoch>`, the corpus size
and the programs changed at each epoch, or `key sources <digest>` where the manifest is not for
this build). The launcher asks it at PLAY and shows its first-start notice (`m_shaders`) when the
version differs from the last start's and the programs changed since are at least a twentieth of
the corpus, or the key is by sources and changed. It cannot know whether the player's host is one
of the profiles.

A source edit after the run (even a comment in `clancy-shader`) makes the manifest stale: that
build keys on the sources again until the tool is run once more. `cargo test -p clancy-shader
--test key` checks that the manifest in the tree reads; check `clancy shader-key` says `key
manifest` before tagging.
