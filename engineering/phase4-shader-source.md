# Reuse immutable shader source work

`ShaderSource` now owns the complete shader bytes, their full BLAKE3 digest, and
one lazily initialized classification shared by its masked variants. Pipeline
identity construction reuses the full digest already calculated at shader
interning, rather than hashing the whole immutable container again for every
pending pipeline. The public short display hash is never substituted for that
full identity. Stage, masked state, translation configuration, every graphics
field (including float bit patterns), and refusal policy remain in the key.

The existing byte-name scheduling/policy checks use cached exact substring
facts, using the existing memchr package for their first classification.
Classification is initialized once across concurrent twins. This preserves
the prior policy; it does not enable any RT skipping, suppress draws, or infer
shader equivalence from a name. Masked twins share the same immutable byte
allocation instead of cloning potentially large containers.

The global shader registry now protects only membership. Each full source/stage
key has a OnceLock initialized outside the registry mutex. Unrelated source
copies and classification can proceed concurrently; equal keys still construct
one Shader. Panics retain OnceLock's retry behavior. Existing source retention
policy is unchanged: this is not a new eviction scheme.

Portable production-source tests cover all 2,048 combinations of classifier
names against independent full scans, owned-byte mutation isolation, pointer
sharing and concurrent classification. Run:

`cargo test --locked --manifest-path tests/fixtures/shader-source/Cargo.toml`

Native CPU integration tests named `phase_four_retained_digests`,
`phase_four_cached_role_policy`, and `phase_four_shader_interning` exercise the
real Shader/Pending objects and independent previous-key oracle. They need
Windows to compile the GPU crate, but do not create a D3D12 device.

A release CPU microbenchmark repeated the identity-source lookup 10,000 times
for a 256 KiB owned container. Full rehashing took 417.613068 ms on the development
Linux host; reading the retained digest took 8.162 microseconds. Source bytes
hashed fall from 2,621,440,000 to zero; 320,000 digest bytes are read instead.
This isolates redundant identity work. It excludes initial hashing, remaining
PSO construction, title execution and the user's hardware, and is not an FPS
prediction. Run the fixture's ignored `phase_four_source_repeated_identity_benchmark`
in release mode to reproduce it.
