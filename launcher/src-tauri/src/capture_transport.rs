//! Transport only launcher-owned capture controls across `play::prepare`.
//!
//! The engine discards ambient LEILA_* switches and reapplies saved settings and
//! explicit --set arguments. Keeping these controls solely in Command::envs
//! therefore silently disables collection. Values remain individual arguments;
//! they are never shell-quoted, reparsed, or taken from the inherited environment.

use std::collections::BTreeMap;

const CONTROLS: &[&str] = &[
    "LEILA_DIAGNOSTICS",
    "LEILA_BENCH_CSV",
    "LEILA_D3D12_DRED",
    "LEILA_EVIDENCE_DIR",
    "LEILA_RECORD",
    "LEILA_RECORD_AT",
    "LEILA_RECORD_FRAMES",
    "LEILA_RECORD_MAX_BYTES",
    "LEILA_RECORD_STAGING_BYTES",
    "LEILA_RECORD_CPU_BYTES",
];

fn managed_assignment(value: &str) -> bool {
    value.split_once('=').is_some_and(|(key, _)| {
        CONTROLS.iter().any(|candidate| key.eq_ignore_ascii_case(candidate))
    })
}

/// Replace managed --set arguments with this request's canonical, unique values.
/// The returned values are also suitable for Command::envs. Validation completes
/// before args changes, and the last occurrence of a requested key wins, matching
/// Command::envs. All unrelated engine arguments retain their order and bytes.
pub(crate) fn append(
    args: &mut Vec<String>,
    requested: &[(String, String)],
) -> Result<Vec<(String, String)>, String> {
    let mut controls = BTreeMap::new();
    for (key, value) in requested {
        if !CONTROLS.contains(&key.as_str()) {
            return Err(format!("unsupported launcher capture control: {key}"));
        }
        if value.contains('\0') {
            return Err(format!("launcher capture control contains a NUL byte: {key}"));
        }
        controls.insert(key.clone(), value.clone());
    }

    let mut next = Vec::with_capacity(args.len() + 2 * controls.len());
    let mut at = 0;
    while at < args.len() {
        if args[at] == "--set"
            && args.get(at + 1).is_some_and(|value| managed_assignment(value))
        {
            at += 2;
        } else if args[at].strip_prefix("--set=").is_some_and(managed_assignment) {
            at += 1;
        } else {
            next.push(args[at].clone());
            at += 1;
        }
    }
    for (key, value) in &controls {
        next.extend(["--set".into(), format!("{key}={value}")]);
    }
    *args = next;
    Ok(controls.into_iter().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(args: &[String]) -> Vec<&str> {
        args.windows(2).filter(|pair| pair[0] == "--set").map(|pair| pair[1].as_str()).collect()
    }

    #[test]
    fn paths_with_spaces_equals_and_quotes_remain_one_exact_argument() {
        let path = r"\\?\C:\Users\machi 47\Capture's folder\run=one\frames.csv";
        let mut args = vec!["play".into(), r"D:\Game folder\game.exe".into()];
        let requested = vec![("LEILA_BENCH_CSV".into(), path.into())];
        assert_eq!(append(&mut args, &requested).unwrap(), requested);
        assert_eq!(args.len(), 4);
        assert_eq!(args[2], "--set");
        assert_eq!(args[3], format!("LEILA_BENCH_CSV={path}"));
        assert_eq!(args[3].split_once('=').unwrap().1, path);
    }

    #[test]
    fn one_request_has_one_value_per_key_and_overrides_old_capture_arguments() {
        let mut args = vec![
            "play".into(), "game.exe".into(), "--set".into(), "LEILA_RECORD=old".into(),
            "--set=leila_diagnostics=0".into(), "--set".into(), "LEILA_FSR_ASYNC=0".into(),
        ];
        let requested = vec![
            ("LEILA_DIAGNOSTICS".into(), "0".into()),
            ("LEILA_DIAGNOSTICS".into(), "1".into()),
            ("LEILA_D3D12_DRED".into(), "crumbs".into()),
        ];
        let forwarded = append(&mut args, &requested).unwrap();
        assert_eq!(forwarded.len(), 2);
        assert_eq!(values(&args), ["LEILA_FSR_ASYNC=0", "LEILA_D3D12_DRED=crumbs", "LEILA_DIAGNOSTICS=1"]);
        assert!(!args.iter().any(|value| value.contains("LEILA_RECORD=")));
        let once = args.clone();
        append(&mut args, &requested).unwrap();
        assert_eq!(args, once, "transport must be idempotent");
    }

    #[test]
    fn every_managed_collector_control_is_forwarded_without_expanding_the_environment() {
        let requested: Vec<_> = CONTROLS.iter().map(|key| ((*key).into(), "value".into())).collect();
        let mut args = vec!["play".into(), "game.exe".into()];
        let returned = append(&mut args, &requested).unwrap();
        assert_eq!(returned.len(), CONTROLS.len());
        assert_eq!(values(&args).len(), CONTROLS.len());
        for (key, value) in returned {
            assert!(values(&args).contains(&format!("{key}={value}").as_str()));
        }
    }

    #[test]
    fn unsupported_or_unrepresentable_controls_leave_arguments_unchanged() {
        for entry in [("LEILA_SECRET", "secret"), ("PATH", "value"), ("LEILA_RECORD", "bad\0path")] {
            let original = vec!["play".into(), "game.exe".into()];
            let mut args = original.clone();
            assert!(append(&mut args, &[(entry.0.into(), entry.1.into())]).is_err());
            assert_eq!(args, original);
        }
    }

    #[test]
    fn no_capture_request_leaves_normal_rendering_arguments_unchanged() {
        let mut args = vec!["play".into(), "game.exe".into(), "--fg-type".into(), "fsr4".into(),
            "--framegen".into(), "2".into(), "--set".into(), "LEILA_BVH_BUILDER=0".into()];
        let original = args.clone();
        assert!(append(&mut args, &[]).unwrap().is_empty());
        assert_eq!(args, original);
    }
}
