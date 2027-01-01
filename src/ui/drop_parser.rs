use std::collections::HashSet;
use std::path::PathBuf;

use gtk4::gdk;
use gtk4::gio;
use gtk4::glib;
use gtk4::prelude::*;
use url::Url;

pub const SUPPORTED_MIME_TYPES: &[&str] = &[
    "text/uri-list",
    "text/x-moz-url",
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
];

const MAX_DROP_BYTES: usize = 1024 * 1024; // 1 MiB safety cap for accidental huge text drops
const READ_CHUNK_SIZE: usize = 8192;
const MAX_PREVIEW_CHARS: usize = 60;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParsedDrop {
    Files {
        files: Vec<PathBuf>,
        skipped_dirs: usize,
    },
    Url(String),
    RejectedAllDirectories {
        skipped_dirs: usize,
    },
    RejectedPlainText {
        preview: String,
    },
    RejectedUnsupported {
        reason: String,
    },
}

pub fn formats_have_supported_payload(formats: &gdk::ContentFormats) -> bool {
    formats.contains_type(gdk::FileList::static_type())
        || formats.contains_type(glib::Type::STRING)
        || SUPPORTED_MIME_TYPES
            .iter()
            .any(|mime| formats.contain_mime_type(mime))
}

pub async fn read_and_parse_drop(drop: &gdk::Drop) -> ParsedDrop {
    match drop
        .read_future(SUPPORTED_MIME_TYPES, glib::Priority::DEFAULT)
        .await
    {
        Ok((stream, mime)) => {
            let bytes = match read_stream_capped(&stream, MAX_DROP_BYTES).await {
                Ok(data) => data,
                Err(err) => {
                    return ParsedDrop::RejectedUnsupported {
                        reason: format!("Không đọc được dữ liệu kéo-thả ({mime}): {err}"),
                    };
                }
            };
            parse_mime_bytes(&mime, &bytes)
        }
        Err(read_err) => {
            if drop.formats().contains_type(gdk::FileList::static_type()) {
                match drop
                    .read_value_future(gdk::FileList::static_type(), glib::Priority::DEFAULT)
                    .await
                {
                    Ok(value) => {
                        if let Ok(file_list) = value.get::<gdk::FileList>() {
                            return parse_gio_files(&file_list.files());
                        }
                    }
                    Err(err) => {
                        return ParsedDrop::RejectedUnsupported {
                            reason: format!("Không đọc được gdk::FileList: {err}"),
                        };
                    }
                }
            }
            ParsedDrop::RejectedUnsupported {
                reason: format!("Không đọc được MIME hợp lệ nào: {read_err}"),
            }
        }
    }
}

async fn read_stream_capped(stream: &gio::InputStream, max_bytes: usize) -> Result<Vec<u8>, String> {
    let mut buf = Vec::new();
    loop {
        let remaining = max_bytes.saturating_sub(buf.len());
        if remaining == 0 {
            break;
        }
        let to_read = remaining.min(READ_CHUNK_SIZE);
        let chunk = stream
            .read_bytes_future(to_read, glib::Priority::DEFAULT)
            .await
            .map_err(|err| err.to_string())?;
        if chunk.is_empty() {
            break;
        }
        buf.extend_from_slice(&chunk);
    }
    Ok(buf)
}

pub fn parse_mime_bytes(mime: &str, bytes: &[u8]) -> ParsedDrop {
    match mime {
        "text/uri-list" => parse_uri_list(&String::from_utf8_lossy(bytes)),
        "text/x-moz-url" => match decode_moz_url(bytes) {
            Some(candidate) => parse_plain_text(&candidate),
            None => ParsedDrop::RejectedUnsupported {
                reason: "Dữ liệu text/x-moz-url rỗng hoặc không hợp lệ".to_owned(),
            },
        },
        "text/plain;charset=utf-8" | "text/plain" | "UTF8_STRING" => {
            parse_plain_text(&String::from_utf8_lossy(bytes))
        }
        other => ParsedDrop::RejectedUnsupported {
            reason: format!("MIME không được hỗ trợ: {other}"),
        },
    }
}

fn parse_gio_files(gio_files: &[gio::File]) -> ParsedDrop {
    let mut lines = Vec::with_capacity(gio_files.len());
    for file in gio_files {
        lines.push(file.uri().to_string());
    }
    parse_uri_list(&lines.join("\n"))
}

pub fn validate_http_url(input: &str) -> Option<String> {
    let trimmed = input.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    if trimmed.is_empty() {
        return None;
    }
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control())
    {
        return None;
    }

    let parsed = Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    let host = parsed.host_str()?;
    if host.is_empty() {
        return None;
    }
    Some(parsed.to_string())
}

pub fn decode_moz_url(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return None;
    }

    let decoded = if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        decode_utf16_le(rest)
    } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        decode_utf16_be(rest)
    } else if bytes.len() >= 8 && bytes.len() % 2 == 0 && bytes[1] == 0 && bytes[3] == 0 {
        // Firefox and Chromium emit BOM-less UTF-16LE for text/x-moz-url on Linux/Wayland.
        decode_utf16_le(bytes)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    };

    let first_line = decoded
        .split(['\r', '\n'])
        .next()?
        .trim_matches(|c: char| c.is_whitespace() || c == '\0');
    if first_line.is_empty() {
        None
    } else {
        Some(first_line.to_owned())
    }
}

fn decode_utf16_le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_le_bytes)
        .collect();
    String::from_utf16_lossy(&units)
}

fn decode_utf16_be(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .copied()
        .map(u16::from_be_bytes)
        .collect();
    String::from_utf16_lossy(&units)
}

pub fn parse_uri_list(raw: &str) -> ParsedDrop {
    let mut files = Vec::new();
    let mut seen_files = HashSet::new();
    let mut skipped_dirs = 0usize;
    let mut missing_or_special = 0usize;
    let mut web_urls = Vec::new();

    for line in raw.lines() {
        let trimmed = line.trim_matches(|c: char| c.is_whitespace() || c == '\0');
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }

        match Url::parse(trimmed) {
            Ok(parsed) if parsed.scheme() == "file" => match parsed.to_file_path() {
                Ok(path) => match std::fs::metadata(&path) {
                    Ok(meta) if meta.is_file() => {
                        if seen_files.insert(path.clone()) {
                            files.push(path);
                        }
                    }
                    Ok(meta) if meta.is_dir() => {
                        skipped_dirs += 1;
                    }
                    Ok(_) | Err(_) => {
                        missing_or_special += 1;
                    }
                },
                Err(()) => {
                    missing_or_special += 1;
                }
            },
            Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => {
                if let Some(valid_url) = validate_http_url(trimmed) {
                    web_urls.push(valid_url);
                }
            }
            _ => {
                missing_or_special += 1;
            }
        }
    }

    if !files.is_empty() {
        ParsedDrop::Files {
            files,
            skipped_dirs,
        }
    } else if skipped_dirs > 0 {
        ParsedDrop::RejectedAllDirectories { skipped_dirs }
    } else if let Some(first_url) = web_urls.into_iter().next() {
        ParsedDrop::Url(first_url)
    } else {
        ParsedDrop::RejectedUnsupported {
            reason: if missing_or_special > 0 {
                format!("Không tìm thấy file thường hoặc URL http/https hợp lệ ({missing_or_special} mục bị bỏ qua)")
            } else {
                "Danh sách URI rỗng".to_owned()
            },
        }
    }
}

pub fn parse_plain_text(raw: &str) -> ParsedDrop {
    let trimmed = raw.trim_matches(|c: char| c.is_whitespace() || c == '\0');
    if let Some(url) = validate_http_url(trimmed) {
        ParsedDrop::Url(url)
    } else {
        ParsedDrop::RejectedPlainText {
            preview: truncate_preview(trimmed, MAX_PREVIEW_CHARS),
        }
    }
}

fn truncate_preview(text: &str, max_chars: usize) -> String {
    let single_line = text.replace(['\r', '\n'], " ");
    let mut chars = single_line.chars();
    let prefix: String = chars.by_ref().take(max_chars).collect();
    if chars.next().is_some() {
        format!("{prefix}…")
    } else {
        prefix
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            let stamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos();
            let path = std::env::temp_dir().join(format!(
                "phonedrop-test-{}-{}-{stamp}",
                std::process::id(),
                label
            ));
            std::fs::create_dir_all(&path).expect("create temp dir");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }

    fn encode_utf16_le(s: &str) -> Vec<u8> {
        let mut out = Vec::with_capacity(s.len() * 2);
        for unit in s.encode_utf16() {
            out.extend_from_slice(&unit.to_le_bytes());
        }
        out
    }

    #[test]
    fn uri_list_accepts_regular_files_with_unicode_and_spaces() {
        let dir = TempDir::new("unicode");
        let file1 = dir.path.join("Tài liệu thử nghiệm.txt");
        let file2 = dir.path.join("ảnh 01.png");
        std::fs::write(&file1, b"abc").expect("write file1");
        std::fs::write(&file2, b"xyz").expect("write file2");

        let uri1 = Url::from_file_path(&file1).expect("uri1");
        let uri2 = Url::from_file_path(&file2).expect("uri2");
        let raw = format!("# comment\r\n{uri1}\r\n\r\n{uri2}\r\n{uri1}\r\n");

        assert_eq!(
            parse_uri_list(&raw),
            ParsedDrop::Files {
                files: vec![file1, file2],
                skipped_dirs: 0,
            }
        );
    }

    #[test]
    fn uri_list_mixed_files_and_dirs_skips_dirs() {
        let dir = TempDir::new("mixed");
        let file1 = dir.path.join("report.pdf");
        let sub1 = dir.path.join("folder-a");
        let sub2 = dir.path.join("folder-b");
        std::fs::write(&file1, b"pdf").expect("write file");
        std::fs::create_dir(&sub1).expect("mkdir sub1");
        std::fs::create_dir(&sub2).expect("mkdir sub2");

        let raw = format!(
            "{}\n{}\n{}\n",
            Url::from_file_path(&sub1).expect("u1"),
            Url::from_file_path(&file1).expect("u2"),
            Url::from_file_path(&sub2).expect("u3"),
        );

        assert_eq!(
            parse_uri_list(&raw),
            ParsedDrop::Files {
                files: vec![file1],
                skipped_dirs: 2,
            }
        );
    }

    #[test]
    fn uri_list_rejects_directories_only() {
        let dir = TempDir::new("dir-only");
        let sub = dir.path.join("only-dir");
        std::fs::create_dir(&sub).expect("mkdir");

        let raw = format!("{}\n", Url::from_file_path(&sub).expect("uri"));
        assert_eq!(
            parse_uri_list(&raw),
            ParsedDrop::RejectedAllDirectories { skipped_dirs: 1 }
        );
    }

    #[test]
    fn uri_list_accepts_https_url() {
        let raw = "# browser drop\r\nhttps://example.com/path?q=1\r\n";
        assert_eq!(
            parse_uri_list(raw),
            ParsedDrop::Url("https://example.com/path?q=1".to_owned())
        );
    }

    #[test]
    fn moz_url_decodes_bomless_utf16_le_with_bom_and_utf8() {
        let payload = "https://mozilla.org/vi/\nMozilla Tiếng Việt\0";
        let bomless_bytes = encode_utf16_le(payload);
        assert_eq!(
            decode_moz_url(&bomless_bytes).as_deref(),
            Some("https://mozilla.org/vi/")
        );

        let mut with_bom = vec![0xFF, 0xFE];
        with_bom.extend_from_slice(&bomless_bytes);
        assert_eq!(
            decode_moz_url(&with_bom).as_deref(),
            Some("https://mozilla.org/vi/")
        );

        let utf8 = b"http://rust-lang.org\nRust Programming Language";
        assert_eq!(decode_moz_url(utf8).as_deref(), Some("http://rust-lang.org"));
    }

    #[test]
    fn parse_mime_bytes_validates_moz_url() {
        let bytes = encode_utf16_le("https://example.org/demo\nDemo Page\0");
        assert_eq!(
            parse_mime_bytes("text/x-moz-url", &bytes),
            ParsedDrop::Url("https://example.org/demo".to_owned())
        );

        let bad_bytes = encode_utf16_le("javascript:alert(1)\nEvil\0");
        assert!(matches!(
            parse_mime_bytes("text/x-moz-url", &bad_bytes),
            ParsedDrop::RejectedPlainText { .. }
        ));
    }

    #[test]
    fn plain_text_accepts_http_https_and_rejects_others() {
        assert_eq!(
            parse_plain_text("  https://wiki.archlinux.org/title/Niri \n"),
            ParsedDrop::Url("https://wiki.archlinux.org/title/Niri".to_owned())
        );
        assert_eq!(
            parse_plain_text("http://192.168.1.10:8080/test"),
            ParsedDrop::Url("http://192.168.1.10:8080/test".to_owned())
        );

        assert!(matches!(
            parse_plain_text("Đây là văn bản thuần tiếng Việt không phải URL"),
            ParsedDrop::RejectedPlainText { .. }
        ));
        assert!(matches!(
            parse_plain_text("https://example.com\nhttps://another.example.com"),
            ParsedDrop::RejectedPlainText { .. }
        ));
        assert!(matches!(
            parse_plain_text("ftp://files.example.com/archive.tar.gz"),
            ParsedDrop::RejectedPlainText { .. }
        ));
        assert!(matches!(
            parse_plain_text("javascript:alert(1)"),
            ParsedDrop::RejectedPlainText { .. }
        ));
    }
}
