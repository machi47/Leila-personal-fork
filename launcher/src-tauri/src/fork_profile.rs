//! The hardware/profile contract for this personal fork. Existing saved options
//! are changed only by the explicit Recommended action; first start uses this
//! profile only when the intended hardware has actually been detected.

use crate::config::{Graphics, Options};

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
        assert!(!options.fsr_async && !options.texture_dirty_mips && !options.readback_join && !options.dstorage_live_staging && !options.dstorage_replay);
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
        assert_eq!(options.starter_pipelines, original.starter_pipelines);
        assert_eq!(options.mod_manifest, original.mod_manifest);
        assert!(!options.mouse_keyboard && !options.english_keyboard && !options.mod_menu);
        assert!(options.texture_dirty_mips && options.readback_join && options.dstorage_live_staging && options.dstorage_replay && options.fsr_async);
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
