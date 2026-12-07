//! Hardware-specific managed engine policy and driver-aware preparation receipts.
//! Apply the same policy to saved options, the UI, preparation and actual launch.
//! This policy does not overwrite independent picture, input or accessibility choices.

use crate::config::{Config, Graphics, Options};

pub const MANAGED_POLICY: &str = "rdna3-personal-1";

// Deliberately change one narrow work-reduction experiment while GPU-hang
// acceptance is outstanding. Native texture upload and asynchronous FG remain
// separate acceptance gates, not blanket on switches.
pub fn manage_engine(options: &mut Options, target: bool) {
    if !target {
        return;
    }
    options.readback_join = true;
    options.texture_dirty_mips = false;
    options.dstorage_live_staging = false;
    options.dstorage_replay = false;
    options.fsr_async = false;
    options.starter_pipelines = Some(true);
    // The old "Unlocked" control sent a 1000 Hz title-rate target.
    // Preserve a user's explicit lower cap; do not assume 60 FPS is achieved.
    if options.fps_cap == 0 || options.fps_cap > 60 {
        options.fps_cap = 60;
    }
}

// Registry metadata is an advisory identity, not proof that a driver blob will
// load. Match the selected GPU, not the first adapter in an arbitrary order.
// Conflicting or incomplete matching rows are unknown, never a ready receipt.
pub fn driver_key(metadata: &serde_json::Value, selected_gpu: Option<&str>) -> Option<String> {
    let gpu = selected_gpu?.trim();
    if gpu.is_empty() {
        return None;
    }
    let mut key = None;
    for row in metadata.get("adapters")?.as_array()? {
        let Some(description) = row.get("description").and_then(|v| v.as_str()) else { continue };
        if !description.trim().eq_ignore_ascii_case(gpu) {
            continue;
        }
        let version = row.get("version")?.as_str()?.trim();
        if version.is_empty() {
            return None;
        }
        let provider = row.get("provider").and_then(|v| v.as_str()).unwrap_or("").trim().to_ascii_lowercase();
        let date = row.get("date").and_then(|v| v.as_str()).unwrap_or("").trim();
        let candidate = serde_json::to_string(&(gpu.to_ascii_lowercase(), version, provider, date)).ok()?;
        if key.as_ref().is_some_and(|old| old != &candidate) {
            return None;
        }
        key = Some(candidate);
    }
    key
}

pub fn preparation_ready(
    cfg: &Config,
    translator: Option<&str>,
    driver: Option<&str>,
    starter: Option<&str>,
) -> bool {
    translator.is_some_and(|v| !v.is_empty() && cfg.preloaded.as_deref() == Some(v))
        && driver.is_some_and(|v| !v.is_empty() && cfg.preloaded_driver.as_deref() == Some(v))
        && (cfg.options.starter_pipelines != Some(true)
            || starter.is_some_and(|v| cfg.starter_done.as_deref() == Some(v)))
}

pub fn matches_target(cpu: &str, vendor: &str, gpu: &str, ram_mb: u64, vram_mb: u64) -> bool {
    let cpu = cpu.to_ascii_uppercase();
    let gpu = gpu.to_ascii_uppercase();
    let gpu_words: Vec<_> = gpu.split(|c: char| !c.is_ascii_alphanumeric()).filter(|s| !s.is_empty()).collect();
    vendor.eq_ignore_ascii_case("AMD")
        && cpu.split(|c: char| !c.is_ascii_alphanumeric()).any(|s| s == "7800X3D")
        && gpu_words.windows(3).any(|words| words == ["RX", "7900", "XT"])
        && ram_mb >= 48 * 1024
        && vram_mb >= 18 * 1024
}

pub fn apply(mut options: Options) -> Options {
    options.preset = "custom".into();
    options.console = "series-x".into();
    options.resolution = "4k".into();
    options.dlss = "off".into();
    options.frame_gen = "fsr".into();
    options.frame_gen_x = 2;
    // This is a rendered-frame ceiling, not a claim that the game achieves it.
    options.fps_cap = 60;
    options.ray_tracing = false;
    options.water_light = false;
    options.graphics = Graphics { fsr_sharpness: 0.55, ..Graphics::preset("high") };
    manage_engine(&mut options, true);
    options
}

#[cfg(test)]
mod tests {
    use super::*;

    const CPU: &str = "AMD Ryzen 7 7800X3D 8-Core Processor";
    const GPU: &str = "AMD Radeon RX 7900 XT";

    #[test]
    fn recognizes_reported_hardware_without_matching_other_cards() {
        assert!(matches_target(CPU, "AMD", GPU, 61088, 20421));
        assert!(matches_target(&CPU.to_lowercase(), "amd", &GPU.to_lowercase(), 61088, 20421));
        for name in ["AMD Radeon RX 7900 XTX", "AMD Radeon RX 7800 XT", "AMD Radeon RX 7900M"] {
            assert!(!matches_target(CPU, "AMD", name, 61088, 24576), "{name}");
        }
        assert!(!matches_target(CPU, "NVIDIA", GPU, 61088, 20421));
        assert!(!matches_target("AMD Ryzen 7 9800X3D", "AMD", GPU, 61088, 20421));
    }

    #[test]
    fn missing_or_low_memory_does_not_select_the_personal_profile() {
        assert!(!matches_target(CPU, "AMD", GPU, 0, 20421));
        assert!(!matches_target(CPU, "AMD", GPU, 32768, 20421));
        assert!(!matches_target(CPU, "AMD", GPU, 61088, 0));
        assert!(!matches_target(CPU, "AMD", GPU, 61088, 16384));
    }

    #[test]
    fn recommendation_is_a_coherent_4k_quality_two_frame_profile() {
        let options = apply(Options::default());
        assert_eq!((options.console.as_str(), options.resolution.as_str(), options.dlss.as_str()), ("series-x", "4k", "off"));
        assert_eq!((options.frame_gen.as_str(), options.frame_gen_x, options.fps_cap), ("fsr", 2, 60));
        assert!(!options.ray_tracing && !options.water_light);
        assert!(options.readback_join && options.starter_pipelines == Some(true));
        assert!(!options.fsr_async && !options.texture_dirty_mips && !options.dstorage_live_staging && !options.dstorage_replay);
        assert_eq!(options.graphics.fsr_sharpness, 0.55);
        assert_eq!(options.graphics.detail_distance, 1.0);
        assert_eq!(options.graphics.grass, 0.8);
    }

    #[test]
    fn recommendation_preserves_independent_user_controls() {
        let original = Options {
            starter_pipelines: Some(false),
            mouse_keyboard: false,
            english_keyboard: false,
            mod_menu: false,
            mod_manifest: Some("mods/manifest.json".into()),
            texture_dirty_mips: true,
            readback_join: true,
            dstorage_live_staging: true,
            dstorage_replay: true,
            fsr_async: true,
            ..Options::default()
        };
        let options = apply(original.clone());
        assert_eq!(options.starter_pipelines, Some(true));
        assert_eq!(options.mod_manifest, original.mod_manifest);
        assert!(!options.mouse_keyboard && !options.english_keyboard && !options.mod_menu);
        assert!(options.readback_join);
        assert!(!options.texture_dirty_mips && !options.dstorage_live_staging && !options.dstorage_replay && !options.fsr_async);
    }


    #[test]
    fn managed_upgrade_preserves_quality_and_controls_but_replaces_old_engine_choices() {
        let mut o = Options {
            console: "series-x".into(), resolution: "4k".into(),
            frame_gen: "off".into(), fps_cap: 0, texture_dirty_mips: true,
            fsr_async: true, starter_pipelines: Some(false), ray_tracing: true,
            ..Options::default()
        };
        let gamma = o.graphics.gamma;
        manage_engine(&mut o, true);
        assert_eq!((o.console.as_str(), o.resolution.as_str(), o.frame_gen.as_str()), ("series-x", "4k", "off"));
        assert!(o.ray_tracing);
        assert_eq!(o.graphics.gamma, gamma);
        assert_eq!(o.fps_cap, 60);
        assert_eq!(o.starter_pipelines, Some(true));
        assert!(o.readback_join);
        assert!(!o.texture_dirty_mips && !o.fsr_async && !o.dstorage_live_staging && !o.dstorage_replay);
        o.fps_cap = 30;
        manage_engine(&mut o, true);
        assert_eq!(o.fps_cap, 30);
        o.fps_cap = 120;
        manage_engine(&mut o, true);
        assert_eq!(o.fps_cap, 60);
    }

    #[test]
    fn other_hardware_retains_its_options() {
        let mut o = Options { fps_cap: 0, fsr_async: true, starter_pipelines: Some(false), ..Options::default() };
        let before = serde_json::to_value(&o).unwrap();
        manage_engine(&mut o, false);
        assert_eq!(serde_json::to_value(&o).unwrap(), before);
    }

    fn driver(version: &str) -> serde_json::Value {
        serde_json::json!({"adapters":[
            {"description":"AMD Radeon(TM) Graphics","version":"32.0.21045.29003"},
            {"description":GPU,"version":version,"date":"11-18-2026","provider":"Advanced Micro Devices, Inc."}
        ]})
    }

    #[test]
    fn driver_key_uses_selected_adapter_not_registry_order() {
        let mut d = driver("32.0.32029.2010");
        let key = driver_key(&d, Some(GPU)).unwrap();
        d["adapters"].as_array_mut().unwrap().reverse();
        assert_eq!(driver_key(&d, Some(GPU)).as_deref(), Some(key.as_str()));
        assert_ne!(driver_key(&driver("old-driver"), Some(GPU)).as_deref(), Some(key.as_str()));
        assert!(driver_key(&d, None).is_none());
        assert!(driver_key(&d, Some("Other GPU")).is_none());
        d["adapters"].as_array_mut().unwrap().push(serde_json::json!({"description":GPU,"version":"conflicting"}));
        assert!(driver_key(&d, Some(GPU)).is_none());
        assert!(driver_key(&driver(""), Some(GPU)).is_none());
    }

    #[test]
    fn old_receipt_driver_change_missing_starter_and_manual_reset_are_not_ready() {
        let mut cfg = Config::default();
        cfg.options.starter_pipelines = Some(true);
        cfg.preloaded = Some("translator".into());
        cfg.starter_done = Some("starter".into());
        let old = driver_key(&driver("old"), Some(GPU)).unwrap();
        let new = driver_key(&driver("new"), Some(GPU)).unwrap();
        assert!(!preparation_ready(&cfg, Some("translator"), Some(&old), Some("starter")));
        cfg.preloaded_driver = Some(old.clone());
        assert!(preparation_ready(&cfg, Some("translator"), Some(&old), Some("starter")));
        assert!(!preparation_ready(&cfg, Some("translator"), Some(&new), Some("starter")));
        assert!(!preparation_ready(&cfg, Some("translator"), None, Some("starter")));
        assert!(!preparation_ready(&cfg, Some("translator"), Some(&old), None));
        assert!(!preparation_ready(&cfg, Some("different"), Some(&old), Some("starter")));
        cfg.preloaded = None;
        assert!(!preparation_ready(&cfg, Some("translator"), Some(&old), Some("starter")));
    }

    #[test]
    fn reading_an_existing_custom_config_does_not_apply_recommendations() {
        let saved = r#"{"options":{"preset":"custom","console":"series-x","resolution":"4k","dlss":"off","frameGen":"off","fpsCap":0},"preloaded":"existing-translator","starterDone":"existing-starter"}"#;
        let config: crate::config::Config = serde_json::from_str(saved).unwrap();
        assert_eq!((config.options.frame_gen.as_str(), config.options.fps_cap), ("off", 0));
        assert_eq!(config.preloaded.as_deref(), Some("existing-translator"));
        assert_eq!(config.starter_done.as_deref(), Some("existing-starter"));
    }
}
