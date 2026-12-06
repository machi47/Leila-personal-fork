# Native queue fixture isolation

The Windows CI command `cargo test --locked -p leila-gpu --lib phase_two_` reached the two queue-age tests and exited with code 3 before printing their results. Both fixtures constructed an empty `Pending` through the production constructor. That constructor also evaluates driver policy: `water_light_left_out` obtains `leila_shader::emit::host_settings()`, and `crashed_the_compiler` calls `crate::host::host()`. As a result, a CPU queue-age test could initialize a D3D12 device and enter production host failure handling on a CI machine. There is no `Pending` destructor responsible for the failure.

`Pending::new_with_policy` now separates construction/classification from the driver-policy callback. The production constructors supply the same shader exclusions and driver crash policy as before. The queue fixtures inject a policy that accepts their empty synthetic work; all real queue state, timestamp, promotion, and age-selection code remains under test. An additional fixture checks that construction invokes its injected policy exactly once, passes the real computed identity, and does not build a driver pipeline. No production shader exclusion or native validation gate is disabled.

Rerun on Windows with captured output exposed:

```powershell
cargo test --locked -p leila-gpu --lib phase_two_ -- --nocapture --test-threads=1
```

The exact GPU unit-test target should also be compiled, rather than relying only on the application's dependency build:

```powershell
cargo check --locked -p leila-gpu --features bench-remote --tests --target x86_64-pc-windows-msvc
```

This fix is source-grounded. A new native CI run is required to establish that the reported process abort is resolved; cross-compilation alone cannot establish that result.
