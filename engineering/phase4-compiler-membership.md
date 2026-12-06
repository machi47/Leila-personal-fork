# Bounded compiler-cache reclamation

The prior `WeakInterner` and `SingleFlight` implementations scanned every entry
under their shared mutex whenever a new key arrived at capacity. The pending
pipeline interner has 16,384 slots. A full live cache therefore did 16,384 weak
reference checks per miss while preventing other workers from accessing it.

Membership now maintains one rotating sweep position per key. A miss inspects
at most 32 existing entries, reclaims one expired entry when found, and otherwise
bypasses sharing while still executing the requested work. Live equal keys join
as before. Expired equal keys reuse their original slot. There is no eviction
of live work and no new timing or logging on this path. The map and sweep ring
are both bounded by the existing capacity. Dead entries beyond the next 32
positions may remain until a later miss; this trades delayed sharing admission
for bounded mutex work without dropping required compilation.

Focused tests cover advancing past live entries, eventual reclamation, repeated
replacement of the same dead key, zero capacity, random mixed lifetimes, shared
concurrent conversion, recursive conversion, failures, panics, and destruction
outside the membership lock. Run `cargo test --locked -p leila-pipeline --lib`.

The release CPU microbenchmark `phase_four_saturated_membership_benchmark` uses
16,384 live keys and 10,000 unrelated misses. On the development Linux host it
measured 244.614962 ms for the prior full sweep and 7.979462 ms for the bounded
sweep. Weak reference inspections fall from 163,840,000 to at most 320,000.
This measures saturated membership only, not shader compilation, frame time,
driver execution, or the user's 7800X3D. No target-game FPS gain is established.
