# Managed personal profile and driver-aware preparation — 2026-12-07

The first repaired diagnostic capture from source 8db2921 showed the 7900 XT
driver-specific pipeline library being rejected as belonging to another driver.
The existing launcher considered the translator receipt sufficient, even after
the Windows display driver changed. It also sent a title rate target of 1000
for the persisted unlocked setting. All five optional performance controls were
off in the actual command. These are different issues from the earlier
DXGI_ERROR_DEVICE_HUNG reports.

The personal profile now applies on matching 7800X3D / RX 7900 XT systems
with at least 48 GiB system RAM and 18 GiB dedicated VRAM, including an existing
configuration. It enables adjacent readback copy joining and starter pipelines,
maps unlocked or above-60 caps to 60, and preserves explicit lower caps, chosen
visual settings, input preferences and modification manifests. Other hardware
keeps its existing controls. The five internal experiments are no longer user
switches on the matching system. This is a deliberate release policy, not an
automatic optimization tuner.

The texture row/upload, streaming live-budget, broad decode replay, and async
FSR paths are held off in this revision. The already-default sparse memory,
scatter decode reuse, cache and translator changes remain active. The selective
texture path still needs real native image/alias/queue acceptance. Adjacent copy
joining is also a targeted trial, not a proven improvement on the 7900 XT.

Preparation readiness now requires the exact translator, selected-adapter
registry driver identity, and requested starter marker to match. Legacy receipts
without driver identity cause an automatic preparation pass. Unknown or ambiguous
driver metadata does not create a ready receipt. A change during preparation
cannot bless a newer driver. The cache itself is preserved; the runtime's own
native driver-library compatibility checks remain authoritative. A registry
identity does not detect all binary changes under the same driver version.

Added portable policy/receipt tests and an integrated launcher argument test.
They cover legacy configuration, preserving user-visible quality, other hardware,
old/new/unknown/ambiguous driver identities, and starter receipt invalidation.
The existing workflow runs the portable profile fixture and launcher compilation
checks. Source review only until those checks execute. No Radeon performance,
frame-time or crash-repair result is claimed.

The existing release workflow is allowed to finish while subsequent work queues.
No game-file modifications or new shader-translator changes are introduced.
