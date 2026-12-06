# Checked host fence waits

> Integration update, December 6: the full Windows-target engine type-check passed. Windows-specific shader tests also type-check. Target GPU execution and title validation remain open. See [current validation](../VALIDATION.md) for the integrated results.

Status: implemented source changes; six GPU-independent protocol tests pass.
Windows compilation and actual GPU execution remain required. These changes
prevent failed waits from being treated as completed GPU work; they are not a
claim to repair a hung driver or to explain the reported cutscene crash.

## Corrected paths

| Path | Previous failure behavior | New behavior |
|---|---|---|
| Deferred residency, `wait_asked` | An unchecked wake could mark residency settled; `UINT64_MAX` looked complete; event failure fell back to a CPU yield loop. | Check the device-loss sentinel, registration, wake and final fence. If event creation fails, use D3D12's documented synchronous null-event wait and validate its result. |
| Queued residency, `before_send` | Ignored `queue.Wait` errors and treated a removed-device fence as complete. | Reject both conditions before submitting dependent work. |
| Relay readback | An unchecked event wake was followed by merging readback memory. | Consume readback data only after checked fence completion. |
| `card_back` | An unchecked event wake was followed by merging readback memory. | Use the same checked fence protocol before merging. |
| Late settlement | A failed event registration merely warned, then continued toward readback and retirement. | Preserve per-flight device-removal reporting and stop on registration, wait or incomplete-fence errors before consuming/recycling resources. |

The common helper first checks whether the target is already complete. Successful
already-complete waits avoid an unnecessary event registration and kernel wait.
This is a source-level reduction in work; its frame-time contribution has not
been measured. When a wait is needed, the same synchronization dependency is
preserved.

## Protocol and tests

`host/fence_wait.rs` contains the production protocol independently of the Windows
bindings. It accepts injected fence-read, registration and wake operations. The
Windows adapter supplies `GetCompletedValue`, `SetEventOnCompletion` and
`WaitForSingleObject`.

```sh
rustc --edition=2024 --test tests/fixtures/fence-wait.rs -o fence-wait-tests
./fence-wait-tests
```

Six tests pass, covering already-complete targets; device loss before waiting;
failed registration; failed/timed-out/abandoned wakes; stale events and device
loss after wake; and correct registration/wait/completion ordering. No GPU or
external dependency is needed for this fixture.

Microsoft defines `UINT64_MAX` from `ID3D12Fence::GetCompletedValue` as device
removal. `WAIT_OBJECT_0` is a signaled event, but the fence is still rechecked to
reject a stale or unrelated signal. A null handle to `SetEventOnCompletion`
requests a synchronous wait; it must not be passed to `WaitForSingleObject`.

- [GetCompletedValue](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12fence-getcompletedvalue)
- [SetEventOnCompletion](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12fence-seteventoncompletion)
- [WaitForSingleObject](https://learn.microsoft.com/en-us/windows/win32/api/synchapi/nf-synchapi-waitforsingleobject)

The helper continues to use an infinite GPU wait when necessary. No arbitrary
timeout, command cancellation, or skipped dependency has been introduced. A
foreign API or driver that never returns still needs a separate watchdog and
diagnostic/recovery design; these returned-error checks do not solve that case.

## Windows acceptance and remaining audit

Run the normal, diagnostics and bench-remote builds against the fixed baseline.
Fault-inject failed registration, failed wake and removed-device completion at
the native boundary and verify that no readback merge, allocator reuse or
resource retirement occurs after failure. Repeat ordinary capture/readback and
residency stress with the D3D12 debug layer, including the copy-queue relay path.
Check that per-flight DRED data is still emitted on device removal.

Other pre-existing paths still merit a separate audit: the mapping-barrier copy
queue, the callback copy-queue helper, diagnostic defragmentation readback, and
provider-specific waits. This change deliberately does not rewrite scheduling,
add cross-thread cancellation, or claim that every wait in the engine is fixed.
