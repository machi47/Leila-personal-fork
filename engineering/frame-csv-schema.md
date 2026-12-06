# Host-frame CSV schema

This is the ordered schema of the engine CSV. Empty cells mean unavailable, not zero.
`G` is a sampled value; `D` is the change in a process counter since the previous
known sample. The first sample of a delta is empty. Work finishing during a frame
can have started earlier. Overlapping CPU waits, queue spans, and worker durations
must not be summed into a frame critical path.

`frame_ms` describes host application-present intervals; it is not a count of unique
simulation frames or physically displayed generated frames. `card_lists_ms` uses
completed timestamp-query samples and can arrive later than the frame that recorded
them. A query is not retired based on elapsed wall-clock time. Automatic per-pipeline
samples are separate bounded, biased observations in the captured logs.

The shared-work columns count live identical requests that reused a result, capacity
bypasses (which still execute), wall time spent joining shader work, aged requested
PSO jobs selected, and speculative sibling requests refused by the bounded queue.
These counters are not timing-savings estimates. All columns preserve unknown values.

| Field | CSV unit | Sampling |
|---|---|---|
| `present` | integer (see field name) | sampled value |
| `host_row` | integer (see field name) | sampled value |
| `pace_frame` | integer (see field name) | sampled value |
| `unix_us` | integer (see field name) | sampled value |
| `elapsed_ms` | milliseconds (raw nanoseconds) | sampled value |
| `frame_ms` | milliseconds (raw nanoseconds) | sampled value |
| `present_call_ms` | milliseconds (raw microseconds) | sampled value |
| `present_status` | integer (see field name) | sampled value |
| `rows_lost` | integer (see field name) | counter delta |
| `tag_present` | integer (see field name) | sampled value |
| `tag_seg` | integer (see field name) | sampled value |
| `tag_x` | floating point | sampled value |
| `tag_y` | floating point | sampled value |
| `tag_z` | floating point | sampled value |
| `tag_heading` | floating point | sampled value |
| `tag_speed` | floating point | sampled value |
| `tag_spare` | floating point | sampled value |
| `tag_seq` | integer (see field name) | sampled value |
| `title_presents` | integer (see field name) | counter delta |
| `title_interval_ms` | milliseconds (raw microseconds) | counter delta |
| `title_in_present_ms` | milliseconds (raw microseconds) | counter delta |
| `submit_before_prep_ms` | milliseconds (raw microseconds) | counter delta |
| `prep_ms` | milliseconds (raw microseconds) | counter delta |
| `copies_ms` | milliseconds (raw microseconds) | counter delta |
| `copies_mb` | decimal MB (raw bytes) | counter delta |
| `tex_refresh_ms` | milliseconds (raw microseconds) | counter delta |
| `tex_refresh_read_mb` | decimal MB (raw bytes) | counter delta |
| `copyback_ms` | milliseconds (raw microseconds) | counter delta |
| `copyback_mb` | decimal MB (raw bytes) | counter delta |
| `worked_ms` | milliseconds (raw microseconds) | counter delta |
| `waited_card_ms` | milliseconds (raw microseconds) | counter delta |
| `card_idle_ms` | milliseconds (raw microseconds) | counter delta |
| `card_idle_behind_ms` | milliseconds (raw microseconds) | counter delta |
| `card_idle_open_ms` | milliseconds (raw microseconds) | sampled value |
| `settles` | integer (see field name) | counter delta |
| `settle_ms` | milliseconds (raw microseconds) | counter delta |
| `card_lists_ms` | milliseconds (raw microseconds) | counter delta |
| `card_lists` | integer (see field name) | counter delta |
| `card_sync_ms` | milliseconds (raw microseconds) | counter delta |
| `card_check_ms` | milliseconds (raw microseconds) | counter delta |
| `card_read_upto_present` | integer (see field name) | sampled value |
| `draws` | integer (see field name) | counter delta |
| `dispatches` | integer (see field name) | counter delta |
| `dropped` | integer (see field name) | counter delta |
| `drop_not_made` | integer (see field name) | counter delta |
| `drop_refused` | integer (see field name) | counter delta |
| `drop_left_out` | integer (see field name) | counter delta |
| `drop_bind` | integer (see field name) | counter delta |
| `drop_other` | integer (see field name) | counter delta |
| `close_failures` | rejected command-list closes | counter delta |
| `empty_recoveries` | command lists whose work was erased by empty recovery | counter delta |
| `pipe_queued` | integer (see field name) | sampled value |
| `pipe_made` | integer (see field name) | counter delta |
| `pipe_made_ms` | milliseconds (raw microseconds) | counter delta |
| `pipe_loaded` | integer (see field name) | counter delta |
| `pipe_loaded_ms` | milliseconds (raw microseconds) | counter delta |
| `pipe_wait_ms` | milliseconds (raw microseconds) | counter delta |
| `pipe_waits_without_pipeline` | integer (see field name) | counter delta |
| `compile_put_off` | integer (see field name) | counter delta |
| `shader_misses` | integer (see field name) | counter delta |
| `shader_hits` | integer (see field name) | counter delta |
| `shader_shared` | integer (see field name) | counter delta |
| `shader_share_bypass` | integer (see field name) | counter delta |
| `shader_share_wait_ms` | milliseconds (raw nanoseconds) | counter delta |
| `pipeline_shared` | integer (see field name) | counter delta |
| `pipeline_share_bypass` | integer (see field name) | counter delta |
| `pipeline_aged` | integer (see field name) | counter delta |
| `pipeline_sibling_full` | integer (see field name) | counter delta |
| `tex_pass_ms` | milliseconds (raw microseconds) | counter delta |
| `tex_passes` | integer (see field name) | counter delta |
| `tex_census_pace` | integer (see field name) | sampled value |
| `tex_queue` | integer (see field name) | sampled value |
| `tex_due` | integer (see field name) | sampled value |
| `tex_due_layer_late` | integer (see field name) | sampled value |
| `tex_due_title_late` | integer (see field name) | sampled value |
| `tex_held_now` | integer (see field name) | sampled value |
| `tex_queue_title_mem` | integer (see field name) | sampled value |
| `tex_partial` | integer (see field name) | sampled value |
| `tex_oldest_due_frames` | integer (see field name) | sampled value |
| `tex_uploaded` | integer (see field name) | counter delta |
| `tex_uploaded_mb` | decimal MB (raw bytes) | counter delta |
| `tex_served_first_look` | integer (see field name) | counter delta |
| `tex_served_first_look_due_frames` | integer (see field name) | counter delta |
| `tex_served_after_absent` | integer (see field name) | counter delta |
| `tex_served_after_absent_write_frames` | integer (see field name) | counter delta |
| `tex_held_room` | integer (see field name) | counter delta |
| `tex_held_room_mb` | decimal MB (raw bytes) | counter delta |
| `tex_pass_cut` | integer (see field name) | counter delta |
| `tex_pass_left` | integer (see field name) | counter delta |
| `tex_let_go` | integer (see field name) | counter delta |
| `tex_let_go_mb` | decimal MB (raw bytes) | counter delta |
| `tex_remade` | integer (see field name) | counter delta |
| `tex_remade_mb` | decimal MB (raw bytes) | counter delta |
| `tex_made` | integer (see field name) | counter delta |
| `tex_streamed_out` | integer (see field name) | counter delta |
| `lvl_left_empty` | integer (see field name) | counter delta |
| `lvl_requeued` | integer (see field name) | counter delta |
| `vram_used_mb` | decimal MB (raw bytes) | sampled value |
| `vram_age_ms` | integer (see field name) | sampled value |
| `vram_budget_mb` | decimal MB (raw bytes) | sampled value |
| `shared_used_mb` | decimal MB (raw bytes) | sampled value |
| `shared_budget_mb` | decimal MB (raw bytes) | sampled value |
| `tex_line_mb` | decimal MB (raw bytes) | sampled value |
| `tex_weighed_mb` | decimal MB (raw bytes) | sampled value |
| `room` | integer (see field name) | sampled value |
| `host_tex_copies_mb` | decimal MB (raw bytes) | sampled value |
| `title_copies_mb` | decimal MB (raw bytes) | sampled value |
| `staging_mb` | decimal MB (raw bytes) | sampled value |
| `proc_private_mb` | decimal MB (raw bytes) | sampled value |
| `proc_ws_mb` | decimal MB (raw bytes) | sampled value |
| `sys_avail_phys_mb` | decimal MB (raw bytes) | sampled value |
| `sys_commit_left_mb` | decimal MB (raw bytes) | sampled value |
| `sys_commit_limit_mb` | decimal MB (raw bytes) | sampled value |
| `host_pressured` | integer (see field name) | sampled value |
| `upload_refused` | integer (see field name) | sampled value |
| `alloc_failed` | integer (see field name) | counter delta |
| `idle_let_go_runs` | integer (see field name) | counter delta |
| `idle_let_go_ms` | milliseconds (raw microseconds) | counter delta |
| `events_lost` | integer (see field name) | counter delta |
