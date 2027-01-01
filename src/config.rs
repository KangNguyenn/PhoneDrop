use std::fmt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use clap::ValueEnum;
use tracing::{debug, warn};

use crate::i18n::Language;

pub const DEFAULT_EDGE_DELAY_MS: u64 = 150;
pub const MAX_EDGE_DELAY_MS: u64 = 1000;
pub const DEFAULT_OVERLAY_OPACITY: f64 = 1.0;
pub const MIN_OVERLAY_OPACITY: f64 = 0.2;
pub const MAX_OVERLAY_OPACITY: f64 = 1.0;
pub const DEFAULT_SENSOR_THICKNESS_PX: i32 = 3;
pub const DEFAULT_SENSOR_SPAN_RATIO: f64 = 0.30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum EdgePosition {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
    None,
}

impl EdgePosition {
    pub fn as_str(self) -> &'static str {
        match self {
            EdgePosition::Bottom => "bottom",
            EdgePosition::Top => "top",
            EdgePosition::Left => "left",
            EdgePosition::Right => "right",
            EdgePosition::None => "none",
        }
    }

    pub fn to_u8(self) -> u8 {
        match self {
            EdgePosition::Bottom => 0,
            EdgePosition::Top => 1,
            EdgePosition::Left => 2,
            EdgePosition::Right => 3,
            EdgePosition::None => 4,
        }
    }

    pub fn from_u8(value: u8) -> Self {
        match value {
            0 => EdgePosition::Bottom,
            1 => EdgePosition::Top,
            2 => EdgePosition::Left,
            3 => EdgePosition::Right,
            4 => EdgePosition::None,
            _ => EdgePosition::Bottom,
        }
    }
}

impl fmt::Display for EdgePosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for EdgePosition {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "bottom" => Ok(EdgePosition::Bottom),
            "top" => Ok(EdgePosition::Top),
            "left" => Ok(EdgePosition::Left),
            "right" => Ok(EdgePosition::Right),
            "none" => Ok(EdgePosition::None),
            other => Err(format!(
                "Invalid PHONEDROP_EDGE value '{other}' (expected one of: bottom, top, left, right, none)"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PersistedSettings {
    pub edge: EdgePosition,
    pub edge_delay_ms: u64,
    pub overlay_opacity: f64,
    pub language: Language,
}

impl Default for PersistedSettings {
    fn default() -> Self {
        Self {
            edge: EdgePosition::Bottom,
            edge_delay_ms: DEFAULT_EDGE_DELAY_MS,
            overlay_opacity: DEFAULT_OVERLAY_OPACITY,
            language: Language::default(),
        }
    }
}

pub fn clamp_opacity(value: f64) -> f64 {
    if value.is_finite() {
        value.clamp(MIN_OVERLAY_OPACITY, MAX_OVERLAY_OPACITY)
    } else {
        DEFAULT_OVERLAY_OPACITY
    }
}

#[derive(Debug, Clone)]
pub struct Config {
    pub edge: EdgePosition,
    pub edge_delay_ms: u64,
    pub overlay_opacity: f64,
    pub language: Language,
    pub sensor_thickness_px: i32,
    pub sensor_span_ratio: f64,
    pub socket_path: PathBuf,
    pub config_path: PathBuf,
}

impl Config {
    pub fn load(
        cli_edge: Option<EdgePosition>,
        cli_edge_delay_ms: Option<u64>,
        cli_opacity: Option<f64>,
        cli_language: Option<Language>,
    ) -> Self {
        let config_path = resolve_config_path();
        let persisted = load_persisted(&config_path);
        let edge = cli_edge.unwrap_or(persisted.edge);
        let edge_delay_ms = cli_edge_delay_ms
            .unwrap_or(persisted.edge_delay_ms)
            .min(MAX_EDGE_DELAY_MS);
        let overlay_opacity = clamp_opacity(cli_opacity.unwrap_or(persisted.overlay_opacity));
        let language = cli_language.unwrap_or(persisted.language);

        Self {
            edge,
            edge_delay_ms,
            overlay_opacity,
            language,
            sensor_thickness_px: DEFAULT_SENSOR_THICKNESS_PX,
            sensor_span_ratio: DEFAULT_SENSOR_SPAN_RATIO,
            socket_path: resolve_socket_path(),
            config_path,
        }
    }
}

pub fn resolve_config_path() -> PathBuf {
    resolve_config_path_from(
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from),
        std::env::var_os("HOME").map(PathBuf::from),
    )
}

fn resolve_config_path_from(xdg_config_home: Option<PathBuf>, home: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = xdg_config_home.filter(|p| !p.as_os_str().is_empty()) {
        return dir.join("phonedrop").join("config.toml");
    }
    if let Some(home_dir) = home.filter(|p| !p.as_os_str().is_empty()) {
        return home_dir
            .join(".config")
            .join("phonedrop")
            .join("config.toml");
    }
    PathBuf::from("/tmp/phonedrop-config.toml")
}

pub fn load_persisted(path: &Path) -> PersistedSettings {
    let content = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return PersistedSettings::default();
        }
        Err(err) => {
            warn!("Không thể đọc file cấu hình {}: {err}", path.display());
            return PersistedSettings::default();
        }
    };

    let mut settings = PersistedSettings::default();
    for raw_line in content.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, raw_val)) = line.split_once('=') else {
            continue;
        };
        let key = key.trim();
        let val = raw_val.trim().trim_matches('"').trim_matches('\'');

        match key {
            "edge" => match val.parse::<EdgePosition>() {
                Ok(edge) => settings.edge = edge,
                Err(err) => warn!(
                    "Bỏ qua cấu hình edge không hợp lệ trong {}: {err}",
                    path.display()
                ),
            },
            "edge_delay_ms" => match val.parse::<u64>() {
                Ok(ms) => settings.edge_delay_ms = ms.min(MAX_EDGE_DELAY_MS),
                Err(err) => warn!(
                    "Bỏ qua cấu hình edge_delay_ms không hợp lệ trong {}: {err}",
                    path.display()
                ),
            },
            "overlay_opacity" => match val.parse::<f64>() {
                Ok(op) => settings.overlay_opacity = clamp_opacity(op),
                Err(err) => warn!(
                    "Bỏ qua cấu hình overlay_opacity không hợp lệ trong {}: {err}",
                    path.display()
                ),
            },
            "language" => match val.parse::<Language>() {
                Ok(lang) => settings.language = lang,
                Err(err) => warn!(
                    "Bỏ qua cấu hình language không hợp lệ trong {}: {err}",
                    path.display()
                ),
            },
            _ => {}
        }
    }

    debug!(
        "Đã nạp cấu hình từ {}: edge={}, edge_delay_ms={}, opacity={:.2}, lang={}",
        path.display(),
        settings.edge,
        settings.edge_delay_ms,
        settings.overlay_opacity,
        settings.language
    );
    settings
}

pub fn save_persisted(path: &Path, settings: PersistedSettings) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.exists() {
            std::fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "Không thể tạo thư mục cấu hình {}: {err}",
                    parent.display()
                )
            })?;
        }
    }

    let clamped_delay = settings.edge_delay_ms.min(MAX_EDGE_DELAY_MS);
    let clamped_opacity = clamp_opacity(settings.overlay_opacity);
    let content = format!(
        "# PhoneDrop configuration\nedge = \"{}\"\nedge_delay_ms = {}\noverlay_opacity = {:.2}\nlanguage = \"{}\"\n",
        settings.edge.as_str(),
        clamped_delay,
        clamped_opacity,
        settings.language.as_str()
    );

    std::fs::write(path, content)
        .map_err(|err| format!("Không thể lưu file cấu hình {}: {err}", path.display()))
}

pub fn resolve_socket_path() -> PathBuf {
    resolve_socket_path_from(std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from))
}

fn resolve_socket_path_from(xdg_runtime_dir: Option<PathBuf>) -> PathBuf {
    if let Some(dir) = xdg_runtime_dir.filter(|p| !p.as_os_str().is_empty()) {
        return dir.join("phonedrop.sock");
    }

    let uid = current_uid();
    PathBuf::from(format!("/tmp/phonedrop-{uid}.sock"))
}

fn current_uid() -> u32 {
    std::fs::metadata("/proc/self")
        .map(|meta| meta.uid())
        .unwrap_or(1000)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    #[test]
    fn parse_edge_position_case_insensitive() {
        assert_eq!("bottom".parse::<EdgePosition>(), Ok(EdgePosition::Bottom));
        assert_eq!("TOP".parse::<EdgePosition>(), Ok(EdgePosition::Top));
        assert_eq!(" Left ".parse::<EdgePosition>(), Ok(EdgePosition::Left));
        assert_eq!("Right".parse::<EdgePosition>(), Ok(EdgePosition::Right));
        assert_eq!("NONE".parse::<EdgePosition>(), Ok(EdgePosition::None));
    }

    #[test]
    fn parse_edge_position_rejects_invalid() {
        assert!("center".parse::<EdgePosition>().is_err());
        assert!("".parse::<EdgePosition>().is_err());
    }

    #[test]
    fn edge_position_u8_round_trip() {
        for edge in [
            EdgePosition::Bottom,
            EdgePosition::Top,
            EdgePosition::Left,
            EdgePosition::Right,
            EdgePosition::None,
        ] {
            assert_eq!(EdgePosition::from_u8(edge.to_u8()), edge);
        }
    }

    #[test]
    fn save_and_load_persisted_round_trip() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("phonedrop-cfg-{}-{stamp}", std::process::id()));
        let path = dir.join("config.toml");

        assert_eq!(load_persisted(&path), PersistedSettings::default());

        let saved = PersistedSettings {
            edge: EdgePosition::Right,
            edge_delay_ms: 220,
            overlay_opacity: 0.75,
            language: Language::En,
        };
        save_persisted(&path, saved).expect("save config");
        let loaded = load_persisted(&path);
        assert_eq!(loaded.edge, EdgePosition::Right);
        assert_eq!(loaded.edge_delay_ms, 220);
        assert!((loaded.overlay_opacity - 0.75).abs() < 1e-6);
        assert_eq!(loaded.language, Language::En);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn clamp_opacity_bounds() {
        assert!((clamp_opacity(0.05) - MIN_OVERLAY_OPACITY).abs() < 1e-6);
        assert!((clamp_opacity(1.5) - MAX_OVERLAY_OPACITY).abs() < 1e-6);
        assert!((clamp_opacity(f64::NAN) - DEFAULT_OVERLAY_OPACITY).abs() < 1e-6);
    }

    #[test]
    fn resolve_config_path_prefers_xdg_config_home() {
        let path = resolve_config_path_from(
            Some(PathBuf::from("/home/user/.myconfig")),
            Some(PathBuf::from("/home/user")),
        );
        assert_eq!(
            path,
            PathBuf::from("/home/user/.myconfig/phonedrop/config.toml")
        );

        let fallback = resolve_config_path_from(None, Some(PathBuf::from("/home/user")));
        assert_eq!(
            fallback,
            PathBuf::from("/home/user/.config/phonedrop/config.toml")
        );
    }

    #[test]
    fn resolve_socket_path_prefers_xdg_runtime_dir() {
        let path = resolve_socket_path_from(Some(PathBuf::from("/run/user/1000")));
        assert_eq!(path, PathBuf::from("/run/user/1000/phonedrop.sock"));
    }

    #[test]
    fn resolve_socket_path_falls_back_when_unset_or_empty() {
        let from_none = resolve_socket_path_from(None);
        let from_empty = resolve_socket_path_from(Some(PathBuf::new()));
        let expected_prefix = "/tmp/phonedrop-";
        assert!(from_none.to_string_lossy().starts_with(expected_prefix));
        assert!(from_none.to_string_lossy().ends_with(".sock"));
        assert_eq!(from_none, from_empty);
    }
}
