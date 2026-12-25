use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const SETTINGS_FILE: &str = "settings.json";
const SETTINGS_VERSION: u32 = 2;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub version: u32,
    pub theme: String,
    pub font_scale: f64,
    pub font_family: String,
    pub palette: ThemePalettes,
}

impl Default for AppSettings {
    fn default() -> Self {
        Self {
            version: SETTINGS_VERSION,
            theme: "light".into(),
            font_scale: 1.0,
            font_family: "geist".into(),
            palette: ThemePalettes::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ThemePalettes {
    pub light: SourcePalette,
    pub dark: SourcePalette,
}

impl Default for ThemePalettes {
    fn default() -> Self {
        Self {
            light: SourcePalette::default(),
            dark: SourcePalette::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct SourcePalette {
    pub brand: String,
    pub white: String,
    pub neutral_light: String,
    pub neutral: String,
    pub black: String,
    pub success: String,
    pub error: String,
    pub danger: String,
    pub warning: String,
}

impl Default for SourcePalette {
    fn default() -> Self {
        Self {
            brand: "#628b48".into(),
            white: "#ffffff".into(),
            neutral_light: "#e6e8e6".into(),
            neutral: "#ced0ce".into(),
            black: "#191919".into(),
            success: "#4c693a".into(),
            error: "#191919".into(),
            danger: "#b0413e".into(),
            warning: "#a85d00".into(),
        }
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct LegacySettings {
    theme: String,
    font_scale: f64,
    font_family: String,
    colors: LegacyThemeColors,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct LegacyThemeColors {
    light: std::collections::BTreeMap<String, String>,
    dark: std::collections::BTreeMap<String, String>,
}

fn settings_path(app: &AppHandle) -> Result<PathBuf, String> {
    let config_dir = app
        .path()
        .app_config_dir()
        .map_err(|error| format!("Unable to locate the app config directory: {error}"))?;
    Ok(config_dir.join(SETTINGS_FILE))
}

#[tauri::command]
pub fn get_app_settings(app: AppHandle) -> Result<AppSettings, String> {
    let path = settings_path(&app)?;
    let contents = match fs::read_to_string(&path) {
        Ok(contents) => contents,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            return Ok(AppSettings::default());
        }
        Err(error) => return Err(format!("Unable to read settings JSON: {error}")),
    };

    let value: Value = serde_json::from_str(&contents)
        .map_err(|error| format!("Settings JSON is invalid: {error}"))?;
    let version = value.get("version").and_then(Value::as_u64).unwrap_or(1) as u32;
    if version == SETTINGS_VERSION {
        let settings: AppSettings = serde_json::from_value(value)
            .map_err(|error| format!("Settings JSON is invalid: {error}"))?;
        validate_settings(&settings)?;
        return Ok(settings);
    }
    if version > SETTINGS_VERSION {
        return Err(format!("Unsupported settings version {version}"));
    }

    let legacy: LegacySettings = serde_json::from_value(value)
        .map_err(|error| format!("Legacy settings JSON is invalid: {error}"))?;
    let settings = migrate_legacy_settings(legacy)?;
    validate_settings(&settings)?;
    let json = serde_json::to_vec_pretty(&settings)
        .map_err(|error| format!("Unable to encode migrated settings JSON: {error}"))?;
    write_settings_file(&path, &json)?;
    Ok(settings)
}

#[tauri::command]
pub fn save_app_settings(app: AppHandle, settings: AppSettings) -> Result<(), String> {
    validate_settings(&settings)?;
    let path = settings_path(&app)?;
    let parent = path
        .parent()
        .ok_or_else(|| "Unable to determine settings directory".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Unable to create settings directory: {error}"))?;

    let json = serde_json::to_vec_pretty(&settings)
        .map_err(|error| format!("Unable to encode settings JSON: {error}"))?;
    write_settings_file(&path, &json)
}

fn migrate_legacy_settings(legacy: LegacySettings) -> Result<AppSettings, String> {
    let mut settings = AppSettings::default();
    if !legacy.theme.is_empty() {
        settings.theme = legacy.theme;
    }
    if legacy.font_scale != 0.0 {
        settings.font_scale = legacy.font_scale;
    }
    if !legacy.font_family.is_empty() {
        settings.font_family = legacy.font_family;
    }

    settings.palette.light =
        migrate_palette(&legacy.colors.light, &settings.palette.light, "light");
    settings.palette.dark = migrate_palette(&legacy.colors.dark, &settings.palette.dark, "dark");
    Ok(settings)
}

fn migrate_palette(
    colors: &std::collections::BTreeMap<String, String>,
    defaults: &SourcePalette,
    mode: &str,
) -> SourcePalette {
    let mut palette = defaults.clone();
    for (role, color) in colors {
        if !is_hex_color(color) {
            continue;
        }
        match role.as_str() {
            "accent" => palette.brand = color.clone(),
            "success" => palette.success = color.clone(),
            "error" => palette.error = color.clone(),
            "danger" => palette.danger = color.clone(),
            "warning" => palette.warning = color.clone(),
            "background" if mode == "light" => palette.white = color.clone(),
            "background" if mode == "dark" => palette.black = color.clone(),
            "surface-raised" if mode == "light" => palette.neutral_light = color.clone(),
            "surface-active" => palette.neutral = color.clone(),
            "text-secondary" if mode == "dark" => palette.neutral_light = color.clone(),
            _ => {}
        }
    }
    palette
}

fn write_settings_file(path: &Path, json: &[u8]) -> Result<(), String> {
    let temporary_path = path.with_extension("json.tmp");
    let backup_path = path.with_extension("json.bak");
    fs::write(&temporary_path, json)
        .map_err(|error| format!("Unable to write settings JSON: {error}"))?;

    if !path.exists() && backup_path.exists() {
        fs::rename(&backup_path, path)
            .map_err(|error| format!("Unable to restore previous settings JSON: {error}"))?;
    }
    if path.exists() {
        if backup_path.exists() {
            fs::remove_file(&backup_path)
                .map_err(|error| format!("Unable to remove stale settings backup: {error}"))?;
        }
        fs::rename(path, &backup_path)
            .map_err(|error| format!("Unable to preserve previous settings JSON: {error}"))?;
    }
    if let Err(error) = fs::rename(&temporary_path, path) {
        if backup_path.exists() {
            return match fs::rename(&backup_path, path) {
                Ok(()) => Err(format!("Unable to replace settings JSON: {error}")),
                Err(restore_error) => Err(format!(
                    "Unable to replace settings JSON: {error}; restoring the previous settings also failed: {restore_error}"
                )),
            };
        }
        return Err(format!("Unable to replace settings JSON: {error}"));
    }
    if backup_path.exists() {
        if let Err(error) = fs::remove_file(&backup_path) {
            eprintln!("settings saved but unable to remove backup file: {error}");
        }
    }
    Ok(())
}

fn validate_settings(settings: &AppSettings) -> Result<(), String> {
    if settings.version != SETTINGS_VERSION {
        return Err(format!("Settings must use version {SETTINGS_VERSION}"));
    }
    if !matches!(settings.theme.as_str(), "light" | "dark") {
        return Err("Theme must be either 'light' or 'dark'".into());
    }
    if !settings.font_scale.is_finite() || !(0.8..=1.25).contains(&settings.font_scale) {
        return Err("Font scale must be between 0.8 and 1.25".into());
    }
    if !matches!(
        settings.font_family.as_str(),
        "geist" | "sans" | "serif" | "monospace"
    ) {
        return Err("Font family is not supported".into());
    }

    for (mode, palette) in [
        ("light", &settings.palette.light),
        ("dark", &settings.palette.dark),
    ] {
        let colors = [
            ("brand", &palette.brand),
            ("white", &palette.white),
            ("neutral_light", &palette.neutral_light),
            ("neutral", &palette.neutral),
            ("black", &palette.black),
            ("success", &palette.success),
            ("error", &palette.error),
            ("danger", &palette.danger),
            ("warning", &palette.warning),
        ];
        for (role, color) in colors {
            if !is_hex_color(color) {
                return Err(format!("Invalid {mode} palette color for '{role}'"));
            }
        }
    }
    Ok(())
}

fn is_hex_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::{
        migrate_legacy_settings, validate_settings, write_settings_file, AppSettings,
        LegacySettings, LegacyThemeColors, SETTINGS_FILE, SETTINGS_VERSION,
    };
    use std::collections::BTreeMap;
    use std::fs;

    #[test]
    fn accepts_arbitrary_valid_colors_without_enforcing_contrast() {
        let mut settings = AppSettings::default();
        settings.palette.light.brand = "#ffffff".into();
        settings.palette.light.white = "#ffffff".into();
        settings.palette.light.black = "#ffffff".into();
        assert!(validate_settings(&settings).is_ok());
    }

    #[test]
    fn rejects_invalid_palette_colors() {
        let mut settings = AppSettings::default();
        settings.palette.light.danger = "red".into();
        assert!(validate_settings(&settings).is_err());
    }

    #[test]
    fn rejects_unsupported_font_scale() {
        let mut settings = AppSettings::default();
        settings.font_scale = 1.26;
        assert!(validate_settings(&settings).is_err());
    }

    #[test]
    fn migrates_legacy_semantic_colors_to_source_palette() {
        let legacy = LegacySettings {
            theme: "dark".into(),
            font_scale: 1.1,
            font_family: "serif".into(),
            colors: LegacyThemeColors {
                light: BTreeMap::from([
                    ("accent".into(), "#123456".into()),
                    ("danger".into(), "#654321".into()),
                ]),
                dark: BTreeMap::from([
                    ("background".into(), "#202020".into()),
                    ("warning".into(), "#abcdef".into()),
                ]),
            },
        };
        let settings = migrate_legacy_settings(legacy).unwrap();
        assert_eq!(settings.version, SETTINGS_VERSION);
        assert_eq!(settings.theme, "dark");
        assert_eq!(settings.font_family, "serif");
        assert_eq!(settings.palette.light.brand, "#123456");
        assert_eq!(settings.palette.light.danger, "#654321");
        assert_eq!(settings.palette.dark.black, "#202020");
        assert_eq!(settings.palette.dark.warning, "#abcdef");
        assert!(validate_settings(&settings).is_ok());
    }

    #[test]
    fn older_settings_json_uses_defaults_for_missing_fields() {
        let settings: AppSettings = serde_json::from_str(
            r##"{"version":2,"theme":"dark","palette":{"light":{"brand":"#123456"}}}"##,
        )
        .unwrap();
        assert_eq!(settings.palette.light.brand, "#123456");
        assert_eq!(settings.palette.dark.brand, "#628b48");
        assert_eq!(settings.palette.light.danger, "#b0413e");
    }
    
    #[test]
    fn replaces_settings_json_without_leaving_a_backup() {
        let directory = std::env::temp_dir().join(format!(
            "mappo-settings-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&directory).unwrap();
        let path = directory.join(SETTINGS_FILE);

        write_settings_file(&path, br#"{"theme":"light"}"#).unwrap();
        write_settings_file(&path, br#"{"theme":"dark"}"#).unwrap();

        let saved: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        assert_eq!(saved["theme"], "dark");
        assert!(!path.with_extension("json.bak").exists());
        fs::remove_dir_all(directory).unwrap();
    }
}
