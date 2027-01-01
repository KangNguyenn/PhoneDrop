pub mod dbus;

use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;

use url::Url;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendCommand {
    SendFiles {
        files: Vec<PathBuf>,
        skipped_dirs: usize,
    },
    SendUrl {
        url: String,
    },
    NotifyInvalidContent {
        detail: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferPayload {
    Files {
        files: Vec<PathBuf>,
        skipped_dirs: usize,
    },
    Url(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransferResult {
    pub device: DeviceInfo,
    pub item_summary: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TransferError {
    DaemonUnavailable(String),
    DeviceUnavailable { device_name: String, reason: String },
    InvalidPayload(String),
    Dbus(String),
}

impl fmt::Display for TransferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransferError::DaemonUnavailable(msg) => write!(f, "{msg}"),
            TransferError::DeviceUnavailable {
                device_name,
                reason,
            } => write!(f, "Thiết bị \"{device_name}\" không sẵn sàng: {reason}"),
            TransferError::InvalidPayload(msg) => write!(f, "Dữ liệu gửi không hợp lệ: {msg}"),
            TransferError::Dbus(msg) => write!(f, "Lỗi D-Bus KDE Connect: {msg}"),
        }
    }
}

impl std::error::Error for TransferError {}

pub trait TransferBackend: Send + Sync {
    fn list_reachable_paired_devices(
        &self,
    ) -> BoxFuture<'_, Result<Vec<DeviceInfo>, TransferError>>;

    fn send_files(
        &self,
        device: &DeviceInfo,
        files: Vec<PathBuf>,
    ) -> BoxFuture<'_, Result<TransferResult, TransferError>>;

    fn send_url(
        &self,
        device: &DeviceInfo,
        url: String,
    ) -> BoxFuture<'_, Result<TransferResult, TransferError>>;
}

pub fn paths_to_file_uris(paths: &[PathBuf]) -> Result<Vec<String>, TransferError> {
    if paths.is_empty() {
        return Err(TransferError::InvalidPayload(
            "Danh sách file rỗng.".to_owned(),
        ));
    }

    let mut uris = Vec::with_capacity(paths.len());
    for path in paths {
        if !path.is_absolute() {
            return Err(TransferError::InvalidPayload(format!(
                "Đường dẫn phải là tuyệt đối: {}",
                path.display()
            )));
        }
        let meta = std::fs::metadata(path).map_err(|err| {
            TransferError::InvalidPayload(format!("Không truy cập được file {}: {err}", path.display()))
        })?;
        if !meta.is_file() {
            return Err(TransferError::InvalidPayload(format!(
                "Không phải file thường: {}",
                path.display()
            )));
        }
        let uri = Url::from_file_path(path).map_err(|()| {
            TransferError::InvalidPayload(format!(
                "Không chuyển đổi được đường dẫn sang URI: {}",
                path.display()
            ))
        })?;
        uris.push(uri.to_string());
    }

    Ok(uris)
}

pub fn sort_devices(devices: &mut [DeviceInfo]) {
    devices.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct MockBackend {
        devices: Vec<DeviceInfo>,
        sent_files: Mutex<Vec<(String, Vec<PathBuf>)>>,
        sent_urls: Mutex<Vec<(String, String)>>,
    }

    impl TransferBackend for MockBackend {
        fn list_reachable_paired_devices(
            &self,
        ) -> BoxFuture<'_, Result<Vec<DeviceInfo>, TransferError>> {
            let devices = self.devices.clone();
            Box::pin(async move { Ok(devices) })
        }

        fn send_files(
            &self,
            device: &DeviceInfo,
            files: Vec<PathBuf>,
        ) -> BoxFuture<'_, Result<TransferResult, TransferError>> {
            let dev = device.clone();
            let count = files.len();
            self.sent_files
                .lock()
                .expect("lock")
                .push((dev.id.clone(), files));
            Box::pin(async move {
                Ok(TransferResult {
                    device: dev,
                    item_summary: format!("{count} file"),
                })
            })
        }

        fn send_url(
            &self,
            device: &DeviceInfo,
            url: String,
        ) -> BoxFuture<'_, Result<TransferResult, TransferError>> {
            let dev = device.clone();
            self.sent_urls
                .lock()
                .expect("lock")
                .push((dev.id.clone(), url.clone()));
            Box::pin(async move {
                Ok(TransferResult {
                    device: dev,
                    item_summary: url,
                })
            })
        }
    }

    #[test]
    fn sort_devices_is_case_insensitive_and_stable_by_id() {
        let mut devices = vec![
            DeviceInfo {
                id: "b".into(),
                name: "pixel 9".into(),
            },
            DeviceInfo {
                id: "a".into(),
                name: "Pixel 9".into(),
            },
            DeviceInfo {
                id: "c".into(),
                name: "Galaxy S24".into(),
            },
        ];
        sort_devices(&mut devices);
        assert_eq!(devices[0].id, "c");
        assert_eq!(devices[1].id, "a");
        assert_eq!(devices[2].id, "b");
    }

    #[test]
    fn paths_to_file_uris_encodes_unicode_and_rejects_dirs() {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("phonedrop-kdec-{}-{stamp}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("mkdir");
        let file = dir.join("báo cáo cuối tuần.txt");
        std::fs::write(&file, b"ok").expect("write");

        let uris = paths_to_file_uris(std::slice::from_ref(&file)).expect("uris");
        assert_eq!(uris.len(), 1);
        assert!(uris[0].starts_with("file:///"));
        assert!(uris[0].contains("%20"));

        assert!(paths_to_file_uris(&[]).is_err());
        assert!(paths_to_file_uris(std::slice::from_ref(&dir)).is_err());
        assert!(paths_to_file_uris(&[PathBuf::from("relative.txt")]).is_err());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn mock_backend_records_transfers() {
        let dev = DeviceInfo {
            id: "dev-1".into(),
            name: "Pixel 8".into(),
        };
        let backend = MockBackend {
            devices: vec![dev.clone()],
            sent_files: Mutex::new(Vec::new()),
            sent_urls: Mutex::new(Vec::new()),
        };

        let list = backend.list_reachable_paired_devices().await.expect("list");
        assert_eq!(list, vec![dev.clone()]);

        let res = backend
            .send_url(&dev, "https://example.com".into())
            .await
            .expect("send_url");
        assert_eq!(res.device.name, "Pixel 8");
        assert_eq!(backend.sent_urls.lock().expect("lock").len(), 1);

        let res_files = backend
            .send_files(&dev, vec![PathBuf::from("/tmp/a.txt")])
            .await
            .expect("send_files");
        assert_eq!(res_files.item_summary, "1 file");
        assert_eq!(backend.sent_files.lock().expect("lock").len(), 1);
    }
}
