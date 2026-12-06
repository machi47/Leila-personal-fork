//! Bounded byte streams with explicit ring order and atomic metadata checkpoints.
//! Stream files contain raw bytes; a rotation can split a UTF-8 character. Reassemble
//! retained segments in summary order before decoding a raw stream. JSON-line process
//! samples use `write_record` so each retained record stays within one segment.

use serde_json::json;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const STREAM_SEGMENTS: usize = 4;

pub(crate) struct RotatingLog {
    directory: PathBuf,
    prefix: String,
    file: std::fs::File,
    segment: usize,
    bytes: usize,
    total_bytes: u64,
    generation: u64,
    segment_generations: [Option<u64>; STREAM_SEGMENTS],
    segment_sizes: [usize; STREAM_SEGMENTS],
    last_summary: Instant,
    attempt: Option<u32>,
    segment_limit: usize,
}

impl RotatingLog {
    pub(crate) fn new(
        directory: &Path,
        prefix: &str,
        attempt: Option<u32>,
        segment_limit: usize,
    ) -> Result<Self, String> {
        if prefix.is_empty()
            || !prefix
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return Err("invalid diagnostic stream prefix".into());
        }
        std::fs::create_dir_all(directory).map_err(|e| e.to_string())?;
        // A preload retry replaces only this explicitly named ring. Never leave
        // stale segments from an earlier attempt mixed into the current attempt.
        for segment in 0..STREAM_SEGMENTS {
            match std::fs::remove_file(directory.join(format!("{prefix}-{segment:03}.log"))) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("could not reset diagnostic stream: {error}")),
            }
        }
        let file = std::fs::File::create(directory.join(format!("{prefix}-000.log")))
            .map_err(|e| e.to_string())?;
        let log = Self {
            directory: directory.into(),
            prefix: prefix.into(),
            file,
            segment: 0,
            bytes: 0,
            total_bytes: 0,
            generation: 0,
            segment_generations: [Some(0), None, None, None],
            segment_sizes: [0; STREAM_SEGMENTS],
            last_summary: Instant::now(),
            attempt,
            segment_limit: segment_limit.max(1),
        };
        log.summary(false, None).map_err(|e| e.to_string())?;
        Ok(log)
    }

    pub(crate) fn summary(&self, finished: bool, error: Option<&str>) -> std::io::Result<()> {
        let mut segments: Vec<_> = self
            .segment_generations
            .iter()
            .enumerate()
            .filter_map(|(index, generation)| {
                generation.map(|generation| (generation, json!({
                "file": format!("{}-{index:03}.log", self.prefix), "generation": generation,
                "bytesAtCheckpoint": self.segment_sizes[index],
            })))
            })
            .collect();
        segments.sort_by_key(|(generation, _)| *generation);
        let summary = json!({
            "schema": 1, "stream": self.prefix, "preloadAttempt": self.attempt,
            "finished": finished, "error": error, "totalBytesWritten": self.total_bytes,
            "segmentBytes": self.segment_limit, "segmentsKept": STREAM_SEGMENTS,
            "currentSegment": self.segment, "wrapped": self.generation >= STREAM_SEGMENTS as u64,
            "segmentsOldestFirst": segments.into_iter().map(|(_, value)| value).collect::<Vec<_>>(),
            "note": "Byte checkpoints may trail the final file after a launcher crash; earlier ring generations are intentionally overwritten.",
        });
        let temporary = self
            .directory
            .join(format!("{}-summary.partial", self.prefix));
        std::fs::write(&temporary, serde_json::to_vec_pretty(&summary)?)?;
        std::fs::rename(
            temporary,
            self.directory.join(format!("{}-summary.json", self.prefix)),
        )
    }

    pub(crate) fn write(&mut self, mut bytes: &[u8]) -> std::io::Result<()> {
        while !bytes.is_empty() {
            if self.bytes == self.segment_limit {
                self.rotate()?;
            }
            let n = bytes.len().min(self.segment_limit - self.bytes);
            self.file.write_all(&bytes[..n])?;
            self.bytes += n;
            self.total_bytes += n as u64;
            self.segment_sizes[self.segment] = self.bytes;
            bytes = &bytes[n..];
        }
        if self.last_summary.elapsed() >= Duration::from_secs(1) {
            self.summary(false, None)?;
            self.last_summary = Instant::now();
        }
        Ok(())
    }

    pub(crate) fn write_record(&mut self, bytes: &[u8]) -> std::io::Result<()> {
        if bytes.len() > self.segment_limit {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "diagnostic record exceeds a segment",
            ));
        }
        if self.bytes + bytes.len() > self.segment_limit {
            self.rotate()?;
        }
        self.write(bytes)
    }

    pub(crate) fn flush(&mut self) -> std::io::Result<()> {
        self.file.flush()
    }

    fn rotate(&mut self) -> std::io::Result<()> {
        self.file.flush()?;
        let segment = (self.segment + 1) % STREAM_SEGMENTS;
        let file = std::fs::File::create(
            self.directory
                .join(format!("{}-{segment:03}.log", self.prefix)),
        )?;
        self.file = file;
        self.segment = segment;
        self.generation += 1;
        self.bytes = 0;
        self.segment_sizes[self.segment] = 0;
        self.segment_generations[self.segment] = Some(self.generation);
        // Persist ordering at the boundary, so a crash before the next periodic
        // checkpoint cannot silently present the overwritten slot as an old one.
        self.summary(false, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::sync::atomic::{AtomicUsize, Ordering};

    static NEXT: AtomicUsize = AtomicUsize::new(0);
    struct Directory(PathBuf);
    impl Directory {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "leila-log-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).unwrap();
            Self(path)
        }
        fn summary(&self, prefix: &str) -> Value {
            serde_json::from_slice(
                &std::fs::read(self.0.join(format!("{prefix}-summary.json"))).unwrap(),
            )
            .unwrap()
        }
    }
    impl Drop for Directory {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn retained(dir: &Directory, prefix: &str) -> Vec<u8> {
        dir.summary(prefix)["segmentsOldestFirst"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|segment| {
                std::fs::read(dir.0.join(segment["file"].as_str().unwrap())).unwrap()
            })
            .collect()
    }

    #[test]
    fn wrapping_preserves_machine_readable_chronological_order_and_caps() {
        let dir = Directory::new();
        let mut log = RotatingLog::new(&dir.0, "stdout", None, 4).unwrap();
        log.write(b"AAAABBBBCCCCDDDDEEEEFF").unwrap();
        log.flush().unwrap();
        log.summary(true, None).unwrap();
        let summary = dir.summary("stdout");
        assert_eq!(retained(&dir, "stdout"), b"CCCCDDDDEEEEFF");
        assert_eq!(summary["totalBytesWritten"], 22);
        assert_eq!(summary["currentSegment"], 1);
        assert_eq!(summary["wrapped"], true);
        let segments = summary["segmentsOldestFirst"].as_array().unwrap();
        assert_eq!(
            segments
                .iter()
                .map(|s| s["generation"].as_u64().unwrap())
                .collect::<Vec<_>>(),
            vec![2, 3, 4, 5]
        );
        for segment in segments {
            assert!(
                std::fs::metadata(dir.0.join(segment["file"].as_str().unwrap()))
                    .unwrap()
                    .len()
                    <= 4
            );
        }
    }

    #[test]
    fn rotation_checkpoint_updates_before_next_periodic_flush() {
        let dir = Directory::new();
        let mut log = RotatingLog::new(&dir.0, "stderr", None, 3).unwrap();
        log.write(b"abcdefghijklmn").unwrap();
        // No explicit final summary: the boundary checkpoint must already know
        // slot zero was overwritten. Byte counts may trail actual bytes by design.
        let summary = dir.summary("stderr");
        assert_eq!(summary["wrapped"], true);
        assert_eq!(summary["currentSegment"], 0);
        assert_eq!(summary["segmentsOldestFirst"][3]["generation"], 4);
    }

    #[test]
    fn utf8_split_across_raw_segments_round_trips_when_reassembled() {
        let dir = Directory::new();
        let mut log = RotatingLog::new(&dir.0, "stdout", None, 3).unwrap();
        let input = "A🦀éZ".as_bytes();
        log.write(input).unwrap();
        log.summary(true, None).unwrap();
        assert_eq!(retained(&dir, "stdout"), input);
        assert_eq!(
            String::from_utf8(retained(&dir, "stdout")).unwrap(),
            "A🦀éZ"
        );
    }

    #[test]
    fn oversized_arbitrary_bytes_are_bounded_without_line_buffering() {
        let dir = Directory::new();
        let mut log = RotatingLog::new(&dir.0, "stdout", None, 17).unwrap();
        let input = vec![0xFF; 17 * 30 + 5];
        log.write(&input).unwrap();
        log.summary(true, None).unwrap();
        assert_eq!(retained(&dir, "stdout"), vec![0xFF; 17 * 3 + 5]);
        assert_eq!(dir.summary("stdout")["totalBytesWritten"], input.len());
    }

    #[test]
    fn preload_retry_clears_only_its_four_known_stream_segments() {
        let dir = Directory::new();
        for index in 0..4 {
            std::fs::write(
                dir.0.join(format!("preload-stdout-{index:03}.log")),
                b"stale",
            )
            .unwrap();
        }
        for file in [
            "stdout-000.log",
            "preload-stderr-000.log",
            "preload-stdout-004.log",
            "notes.txt",
        ] {
            std::fs::write(dir.0.join(file), b"keep").unwrap();
        }
        let mut log = RotatingLog::new(&dir.0, "preload-stdout", Some(2), 32).unwrap();
        log.write(b"new attempt").unwrap();
        log.summary(true, None).unwrap();
        assert_eq!(retained(&dir, "preload-stdout"), b"new attempt");
        for index in 1..4 {
            assert!(!dir
                .0
                .join(format!("preload-stdout-{index:03}.log"))
                .exists());
        }
        for file in [
            "stdout-000.log",
            "preload-stderr-000.log",
            "preload-stdout-004.log",
            "notes.txt",
        ] {
            assert_eq!(std::fs::read(dir.0.join(file)).unwrap(), b"keep");
        }
        assert_eq!(dir.summary("preload-stdout")["preloadAttempt"], 2);
    }

    #[test]
    fn rotation_write_error_preserves_previous_index_and_surfaces_error() {
        let dir = Directory::new();
        let mut log = RotatingLog::new(&dir.0, "stderr", None, 4).unwrap();
        log.write(b"done").unwrap();
        std::fs::create_dir(dir.0.join("stderr-001.log")).unwrap();
        let error = log.write(b"failure").unwrap_err();
        log.summary(true, Some(&error.to_string())).unwrap();
        let summary = dir.summary("stderr");
        assert_eq!(summary["currentSegment"], 0);
        assert_eq!(summary["totalBytesWritten"], 4);
        assert!(summary["error"].as_str().is_some_and(|s| !s.is_empty()));
        assert_eq!(retained(&dir, "stderr"), b"done");
    }

    #[test]
    fn final_metadata_reports_completion_and_known_stream_error() {
        let dir = Directory::new();
        let log = RotatingLog::new(&dir.0, "stderr", None, 4).unwrap();
        log.summary(true, Some("disk full; continued draining"))
            .unwrap();
        let summary = dir.summary("stderr");
        assert_eq!(summary["finished"], true);
        assert_eq!(summary["error"], "disk full; continued draining");
        assert_eq!(summary["totalBytesWritten"], 0);
        assert!(!dir.0.join("stderr-summary.partial").exists());
    }

    #[test]
    fn structured_records_remain_whole_across_rotations() {
        let dir = Directory::new();
        let mut log = RotatingLog::new(&dir.0, "process", None, 18).unwrap();
        for n in 0..10 {
            log.write_record(format!("{{\"n\":{n}}}\n").as_bytes())
                .unwrap();
        }
        log.summary(true, None).unwrap();
        for segment in dir.summary("process")["segmentsOldestFirst"]
            .as_array()
            .unwrap()
        {
            let content =
                std::fs::read_to_string(dir.0.join(segment["file"].as_str().unwrap())).unwrap();
            assert!(content.ends_with('\n'));
            for line in content.lines() {
                serde_json::from_str::<Value>(line).unwrap();
            }
        }
        assert_eq!(
            log.write_record(&[b'x'; 19]).unwrap_err().kind(),
            std::io::ErrorKind::InvalidInput
        );
    }

    #[test]
    fn unsafe_prefix_is_rejected_without_creating_paths() {
        let dir = Directory::new();
        for prefix in ["../outside", "bad/path", "", "a.b"] {
            assert!(RotatingLog::new(&dir.0, prefix, None, 4).is_err());
        }
        assert_eq!(std::fs::read_dir(&dir.0).unwrap().count(), 0);
    }
}
