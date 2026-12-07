# Decision table (lane 06)

Read the source IDs in sources.json and exact hypothesis records. Decisions govern implementation eligibility, not demonstrated GTA VI performance.

| Decision | Actual function boundary | Work removed / guard | Owner / falsifier |
|---|---|---|---|
| Implement now | dstorage::work, execute, Files::read_at, read_source, Lanes::finish (L01,L20) | IOCP eligible compressed file acquisition; removes CPU decoder occupancy during read waits, no extra copy; preserve fallback and actual completion | 04 H01/H03; fixture 02/07, native short read/close |
| Already implemented | Lanes::cancel/cancel_with_tag (L03) | Pending matching reads removed; no persistent cancel rule, no premature finish of running work | 04 H02; fixture 01/02 |
| Already implemented | into_pages/Decoded::get_or_fill/transfer::write_mappings (L02,L03) | Fragmented retry avoids extra allocation/decode; direct path unchanged | 04 H04; fixture 04/05 |
| Already implemented | Lanes::start/fits and page_list/refresh_list (L03) | Four bypass starts max and reused page-list vector; preserve large exception | 04 H12; fixture 13 |
| Eligible only with guard | Files::read_at/read_source (L01,L20) | Adjacent source reads reduce IO issue calls, not necessarily bytes; prove stable file and per-request result; short/partial and cancellation fallback | 04 H05; fixture 03/05 + coalescing model |
| Needs target report | Decoded::get_or_fill, read_source (L03) | Cross-request cache removes decode only for independently verified immutable block identity; bounded capacity | 04 H13; fixture 14 |
| Needs target report | Lanes::start, staging_bytes, cancel_with_tag (L02,L03) | Prefetch may hide demand wait; may instead waste bytes and starve demand. Source-only guard | 04 H14; fixture 13 + coalescing model |
| Already implemented | inplace::current_cover, visit_other_views, watch::stream_written (L04) | Generation-safe reverse aliases, no per-page temporary vector, inline single alias | 01 H06; fixture 08/16 |
| Eligible only with guard | Shadow::refresh/refresh_ranges, changed_runs_with, Host::submit, heap_twin::sync (L05–L09) | Producer snapshots remove repeated discovery/refresh/diff/copy for proven CPU-written coverage; retain exact late binding and fallback | 01 H08/H16; lane 08 exact table mandatory |
| Implement now | HostHeap::direct_table_reads/late_table_copies, HostList::late_table_refreshes (L06) | Preserve current same-frame SRV handshake in new backing; no redundant stale refresh accepted | 01/02 H07 fixture 10 |
| Reject blanket optimization | Shadow::read_side, pending_refresh_spans, wait_host_fence (L05,L07,L08) | GPU-written control data needs real fence/visibility; only proven unrelated ranges can avoid waits | 01/09 H10 fixture 11 |
| Implement now | HostList::close, Host::submit, retire_resource (L05,L10) | Correct discard/retire; retain all submitted versions/fences. No skipped draw speedup | 01/09 H09/H11 fixture 09/12 |
| Implement now | XAsyncBegin/XAsyncGetResult/complete_call/release (L11,L21) | Linearizable admission/result ownership; removes stale cleanup/duplicate provider work, not title crash claim | 05 H15 fixture 15 |
| Reject inference | leila_loader::prepare, dstorage::enqueue_request, Host::submit (L12) | No script VM or CPU instruction emulation optimization justified by older script integration | 09 H17 |
| Eligible only with guard | watch::stream_written, Shadow::refresh, retire_resource (L04,L05,L08) | Share physical backing only with precise version + owner coverage; no resource-layout inference | 01/02 H18 fixture 08/12 |
