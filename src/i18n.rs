use std::fmt;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::atomic::{AtomicU8, Ordering};

use clap::ValueEnum;

use crate::config::EdgePosition;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum)]
pub enum Language {
    #[default]
    Vi,
    En,
}

impl Language {
    pub fn as_str(self) -> &'static str {
        match self {
            Language::Vi => "vi",
            Language::En => "en",
        }
    }

    pub fn to_u8(self) -> u8 {
        match self {
            Language::Vi => 0,
            Language::En => 1,
        }
    }

    pub fn from_u8(value: u8) -> Self {
        match value {
            1 => Language::En,
            _ => Language::Vi,
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Language {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "vi" | "vn" | "vietnamese" => Ok(Language::Vi),
            "en" | "eng" | "english" => Ok(Language::En),
            other => Err(format!(
                "Invalid language '{other}' (expected one of: vi, en)"
            )),
        }
    }
}

pub struct SharedLanguage {
    code: AtomicU8,
}

impl SharedLanguage {
    pub fn new(lang: Language) -> Self {
        Self {
            code: AtomicU8::new(lang.to_u8()),
        }
    }

    pub fn get(&self) -> Language {
        Language::from_u8(self.code.load(Ordering::Acquire))
    }

    pub fn set(&self, lang: Language) {
        self.code.store(lang.to_u8(), Ordering::Release);
    }
}

pub fn edge_label(lang: Language, edge: EdgePosition) -> &'static str {
    match (lang, edge) {
        (Language::Vi, EdgePosition::Bottom) => "Dưới (bottom)",
        (Language::Vi, EdgePosition::Top) => "Trên (top)",
        (Language::Vi, EdgePosition::Left) => "Trái (left)",
        (Language::Vi, EdgePosition::Right) => "Phải (right)",
        (Language::Vi, EdgePosition::None) => "Tắt cảm biến mép (none)",
        (Language::En, EdgePosition::Bottom) => "Bottom",
        (Language::En, EdgePosition::Top) => "Top",
        (Language::En, EdgePosition::Left) => "Left",
        (Language::En, EdgePosition::Right) => "Right",
        (Language::En, EdgePosition::None) => "Disabled (none)",
    }
}

pub fn overlay_checking_devices(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Đang kiểm tra thiết bị KDE Connect...",
        Language::En => "Checking KDE Connect devices...",
    }
}

pub fn overlay_send_to(lang: Language, device_name: &str) -> String {
    match lang {
        Language::Vi => format!("Gửi tới: {device_name}"),
        Language::En => format!("Send to: {device_name}"),
    }
}

pub fn overlay_send_subtitle(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Thả file thường hoặc liên kết (http/https) vào đây",
        Language::En => "Drop regular files or links (http/https) here",
    }
}

pub fn overlay_daemon_offline_title(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "KDE Connect chưa chạy",
        Language::En => "KDE Connect is not running",
    }
}

pub fn overlay_daemon_offline_subtitle(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Hãy khởi chạy KDE Connect trên máy tính để gửi",
        Language::En => "Start KDE Connect on your computer to send",
    }
}

pub fn overlay_no_device_title(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Chưa có thiết bị trực tuyến",
        Language::En => "No online device available",
    }
}

pub fn overlay_no_device_subtitle(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Kết nối điện thoại đã ghép đôi hoặc chọn từ khay hệ thống",
        Language::En => "Connect a paired phone or select one from the system tray",
    }
}

pub fn overlay_cancel_title(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Hủy (không gửi)",
        Language::En => "Cancel (do not send)",
    }
}

pub fn overlay_cancel_subtitle(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Thả ở đây, nhấp chuột hoặc bấm Esc để đóng — file gốc được giữ nguyên",
        Language::En => "Drop here, click, or press Esc to close — original files stay untouched",
    }
}

pub fn settings_window_title(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "PhoneDrop — Cài đặt",
        Language::En => "PhoneDrop — Settings",
    }
}

pub fn settings_edge_label(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Cạnh kích hoạt:",
        Language::En => "Trigger edge:",
    }
}

pub fn settings_delay_label(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Độ trễ bung lớp phủ (ms):",
        Language::En => "Expand delay (ms):",
    }
}

pub fn settings_opacity_label(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Độ mờ lớp phủ:",
        Language::En => "Overlay opacity:",
    }
}

pub fn settings_language_label(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Ngôn ngữ:",
        Language::En => "Language:",
    }
}

pub fn settings_hint(lang: Language) -> &'static str {
    match lang {
        Language::Vi => {
            "Giữ con trỏ kéo-thả tại mép đủ thời gian trên để tránh bung nhầm (khuyến nghị 100–250 ms)."
        }
        Language::En => {
            "Hold the dragged cursor at the screen edge for this duration to avoid accidental triggers (recommended 100–250 ms)."
        }
    }
}

pub fn settings_close_btn(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Đóng",
        Language::En => "Close",
    }
}

pub fn settings_save_btn(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Lưu & Áp dụng",
        Language::En => "Save & Apply",
    }
}

pub fn tray_refresh(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Làm mới thiết bị",
        Language::En => "Refresh devices",
    }
}

pub fn tray_toggle_overlay(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Mở / Đóng lớp phủ",
        Language::En => "Toggle overlay",
    }
}

pub fn tray_settings(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Cài đặt...",
        Language::En => "Settings...",
    }
}

pub fn tray_quit(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Thoát",
        Language::En => "Quit",
    }
}

pub fn notify_sending_title(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "PhoneDrop — Đang gửi",
        Language::En => "PhoneDrop — Sending",
    }
}

pub fn notify_sending_body(lang: Language, device_name: &str, summary: &str) -> String {
    match lang {
        Language::Vi => format!("Đang gửi \"{summary}\" tới {device_name}..."),
        Language::En => format!("Sending \"{summary}\" to {device_name}..."),
    }
}

pub fn notify_success_title(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "PhoneDrop — Đã gửi",
        Language::En => "PhoneDrop — Sent",
    }
}

pub fn notify_success_body(lang: Language, device_name: &str, summary: &str) -> String {
    match lang {
        Language::Vi => format!("Đã chuyển \"{summary}\" sang {device_name}."),
        Language::En => format!("Sent \"{summary}\" to {device_name}."),
    }
}

pub fn notify_invalid_title(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "PhoneDrop — Nội dung không hợp lệ",
        Language::En => "PhoneDrop — Invalid content",
    }
}

pub fn notify_dirs_only_detail(lang: Language, skipped_dirs: usize) -> String {
    match lang {
        Language::Vi => format!(
            "Không hỗ trợ gửi thư mục ({skipped_dirs} thư mục đã bị bỏ qua). Hãy kéo file thường."
        ),
        Language::En => format!(
            "Sending folders is not supported ({skipped_dirs} folder(s) skipped). Please drag regular files."
        ),
    }
}

pub fn notify_plain_text_detail(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Chỉ hỗ trợ liên kết http:// hoặc https:// (không hỗ trợ văn bản thuần).",
        Language::En => "Only http:// or https:// links are supported (plain text is rejected).",
    }
}

pub fn notify_daemon_offline_title(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "KDE Connect chưa chạy",
        Language::En => "KDE Connect not running",
    }
}

pub fn notify_daemon_offline_detail(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Hãy mở KDE Connect trên máy tính rồi thử lại.",
        Language::En => "Please start KDE Connect on your computer and try again.",
    }
}

pub fn notify_no_device_title(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Chưa có thiết bị nhận",
        Language::En => "No target device",
    }
}

pub fn notify_no_device_detail(lang: Language) -> &'static str {
    match lang {
        Language::Vi => {
            "Chưa có điện thoại nào đã ghép đôi và đang trực tuyến trên KDE Connect."
        }
        Language::En => "No paired and reachable phone is currently connected in KDE Connect.",
    }
}

pub fn notify_transfer_failed_title(lang: Language) -> &'static str {
    match lang {
        Language::Vi => "Gửi thất bại",
        Language::En => "Transfer failed",
    }
}

pub fn format_files_summary_i18n(
    lang: Language,
    files: &[PathBuf],
    skipped_dirs: usize,
) -> String {
    let base = if files.len() == 1 {
        files[0]
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "1 file".to_owned())
    } else {
        match lang {
            Language::Vi => format!("{} file", files.len()),
            Language::En => format!("{} files", files.len()),
        }
    };

    if skipped_dirs > 0 {
        match lang {
            Language::Vi => format!("{base} (đã bỏ qua {skipped_dirs} thư mục)"),
            Language::En => format!("{base} (skipped {skipped_dirs} folder(s))"),
        }
    } else {
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_parsing_and_u8_round_trip() {
        assert_eq!("vi".parse::<Language>(), Ok(Language::Vi));
        assert_eq!("Vietnamese".parse::<Language>(), Ok(Language::Vi));
        assert_eq!("en".parse::<Language>(), Ok(Language::En));
        assert_eq!("ENGLISH".parse::<Language>(), Ok(Language::En));
        assert!("fr".parse::<Language>().is_err());

        assert_eq!(Language::from_u8(Language::Vi.to_u8()), Language::Vi);
        assert_eq!(Language::from_u8(Language::En.to_u8()), Language::En);
    }

    #[test]
    fn format_files_summary_both_languages() {
        let multi = vec![PathBuf::from("/tmp/a.txt"), PathBuf::from("/tmp/b.txt")];
        assert_eq!(
            format_files_summary_i18n(Language::Vi, &multi, 1),
            "2 file (đã bỏ qua 1 thư mục)"
        );
        assert_eq!(
            format_files_summary_i18n(Language::En, &multi, 1),
            "2 files (skipped 1 folder(s))"
        );
    }
}
