use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use tokio::sync::{mpsc, watch, RwLock};
use tracing::{debug, error, info, warn};
use zbus::wire::OwnedVariant;
use zbus::{fdo, Connection, Error as ZbusError};

use crate::i18n::{self, SharedLanguage};
use crate::kdeconnect::{
    paths_to_file_uris, sort_devices, BackendCommand, BoxFuture, DeviceInfo, TransferBackend,
    TransferError, TransferPayload, TransferResult,
};
use crate::notify::Notifier;
use crate::tray::DeviceSelectionState;

pub const KDECONNECT_BUS: &str = "org.kde.kdeconnect";
pub const DAEMON_PATH: &str = "/modules/kdeconnect";
pub const DAEMON_IFACE: &str = "org.kde.kdeconnect.daemon";
pub const DEVICE_IFACE: &str = "org.kde.kdeconnect.device";
pub const SHARE_IFACE: &str = "org.kde.kdeconnect.device.share";

pub struct DbusKdeConnectBackend {
    connection: RwLock<Option<Connection>>,
}

impl DbusKdeConnectBackend {
    pub fn new() -> Self {
        Self {
            connection: RwLock::new(None),
        }
    }

    async fn session_connection(&self) -> Result<Connection, TransferError> {
        {
            let guard = self.connection.read().await;
            if let Some(conn) = guard.as_ref() {
                return Ok(conn.clone());
            }
        }

        let conn = Connection::session().await.map_err(classify_dbus_error)?;
        let mut guard = self.connection.write().await;
        if let Some(existing) = guard.as_ref() {
            return Ok(existing.clone());
        }
        *guard = Some(conn.clone());
        Ok(conn)
    }

    async fn fetch_reachable_paired_ids(
        &self,
        conn: &Connection,
    ) -> Result<Vec<String>, TransferError> {
        let reply = conn
            .call_method(
                Some(KDECONNECT_BUS),
                DAEMON_PATH,
                Some(DAEMON_IFACE),
                "devices",
                &(true, true),
            )
            .await
            .map_err(classify_dbus_error)?;

        reply
            .body()
            .deserialize::<Vec<String>>()
            .map_err(|err| TransferError::Dbus(format!("Không giải mã được danh sách thiết bị: {err}")))
    }

    async fn fetch_device_name(&self, conn: &Connection, device_id: &str) -> String {
        let path = format!("{DAEMON_PATH}/devices/{device_id}");
        let result = conn
            .call_method(
                Some(KDECONNECT_BUS),
                path.as_str(),
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(DEVICE_IFACE, "name"),
            )
            .await;

        if let Ok(reply) = result {
            if let Ok(variant) = reply.body().deserialize::<OwnedVariant>() {
                if let Ok(name) = String::try_from(variant) {
                    if !name.trim().is_empty() {
                        return name;
                    }
                }
            }
        }

        device_id.to_owned()
    }

    async fn ensure_device_ready(
        &self,
        conn: &Connection,
        device: &DeviceInfo,
    ) -> Result<(), TransferError> {
        let ids = self.fetch_reachable_paired_ids(conn).await?;
        if ids.iter().any(|id| id == &device.id) {
            Ok(())
        } else {
            Err(TransferError::DeviceUnavailable {
                device_name: device.name.clone(),
                reason: "Thiết bị đã mất kết nối hoặc chưa được ghép đôi trên KDE Connect."
                    .to_owned(),
            })
        }
    }
}

impl Default for DbusKdeConnectBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl TransferBackend for DbusKdeConnectBackend {
    fn list_reachable_paired_devices(
        &self,
    ) -> BoxFuture<'_, Result<Vec<DeviceInfo>, TransferError>> {
        Box::pin(async move {
            let conn = self.session_connection().await?;

            let mut devices = match conn
                .call_method(
                    Some(KDECONNECT_BUS),
                    DAEMON_PATH,
                    Some(DAEMON_IFACE),
                    "deviceNames",
                    &(true, true),
                )
                .await
            {
                Ok(reply) => {
                    let map: HashMap<String, String> = reply.body().deserialize().map_err(|err| {
                        TransferError::Dbus(format!("Không giải mã được deviceNames: {err}"))
                    })?;
                    map.into_iter()
                        .map(|(id, name)| DeviceInfo { id, name })
                        .collect::<Vec<_>>()
                }
                Err(err) if is_unknown_method(&err) => {
                    debug!("KDE Connect không có deviceNames; fallback sang devices() + Get(name)");
                    let ids = self.fetch_reachable_paired_ids(&conn).await?;
                    let mut list = Vec::with_capacity(ids.len());
                    for id in ids {
                        let name = self.fetch_device_name(&conn, &id).await;
                        list.push(DeviceInfo { id, name });
                    }
                    list
                }
                Err(err) => return Err(classify_dbus_error(err)),
            };

            sort_devices(&mut devices);
            Ok(devices)
        })
    }

    fn send_files(
        &self,
        device: &DeviceInfo,
        files: Vec<PathBuf>,
    ) -> BoxFuture<'_, Result<TransferResult, TransferError>> {
        let device = device.clone();
        Box::pin(async move {
            let uris = paths_to_file_uris(&files)?;
            let conn = self.session_connection().await?;
            self.ensure_device_ready(&conn, &device).await?;

            let share_path = format!("{DAEMON_PATH}/devices/{}/share", device.id);
            let batch_result = conn
                .call_method(
                    Some(KDECONNECT_BUS),
                    share_path.as_str(),
                    Some(SHARE_IFACE),
                    "shareUrls",
                    &(uris.clone(),),
                )
                .await;

            match batch_result {
                Ok(_) => {}
                Err(err) if is_unknown_method(&err) => {
                    debug!("shareUrls không khả dụng; gửi từng file bằng shareUrl");
                    for uri in uris {
                        conn.call_method(
                            Some(KDECONNECT_BUS),
                            share_path.as_str(),
                            Some(SHARE_IFACE),
                            "shareUrl",
                            &(uri,),
                        )
                        .await
                        .map_err(classify_dbus_error)?;
                    }
                }
                Err(err) => return Err(classify_dbus_error(err)),
            }

            let summary = if files.len() == 1 {
                files[0]
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "1 file".to_owned())
            } else {
                format!("{} file", files.len())
            };

            Ok(TransferResult {
                device,
                item_summary: summary,
            })
        })
    }

    fn send_url(
        &self,
        device: &DeviceInfo,
        url: String,
    ) -> BoxFuture<'_, Result<TransferResult, TransferError>> {
        let device = device.clone();
        Box::pin(async move {
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err(TransferError::InvalidPayload(
                    "Chỉ hỗ trợ liên kết http:// hoặc https://.".to_owned(),
                ));
            }

            let conn = self.session_connection().await?;
            self.ensure_device_ready(&conn, &device).await?;

            let share_path = format!("{DAEMON_PATH}/devices/{}/share", device.id);
            conn.call_method(
                Some(KDECONNECT_BUS),
                share_path.as_str(),
                Some(SHARE_IFACE),
                "shareUrl",
                &(url.clone(),),
            )
            .await
            .map_err(classify_dbus_error)?;

            Ok(TransferResult {
                device,
                item_summary: url,
            })
        })
    }
}

/// Dispatches transfer and validation-notification commands from the GTK4 UI thread
/// onto detached Tokio tasks so closing/collapsing the overlay never interrupts sending.
pub async fn run_backend_command_loop(
    mut rx: mpsc::UnboundedReceiver<BackendCommand>,
    backend: Arc<dyn TransferBackend>,
    selection: Arc<DeviceSelectionState>,
    notifier: Arc<Notifier>,
    shared_language: Arc<SharedLanguage>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    loop {
        let cmd = tokio::select! {
            maybe_cmd = rx.recv() => match maybe_cmd {
                Some(cmd) => cmd,
                None => break,
            },
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    debug!("Dừng backend command loop theo tín hiệu shutdown");
                    break;
                }
                continue;
            }
        };

        let lang = shared_language.get();

        match cmd {
            BackendCommand::NotifyInvalidContent { detail } => {
                let n = Arc::clone(&notifier);
                tokio::spawn(async move {
                    n.notify_invalid_content(&detail).await;
                });
            }
            BackendCommand::SendFiles {
                files,
                skipped_dirs,
            } => {
                let snap = selection.snapshot();
                if !snap.daemon_available {
                    let n = Arc::clone(&notifier);
                    tokio::spawn(async move {
                        n.notify_error(
                            i18n::notify_daemon_offline_title(lang),
                            i18n::notify_daemon_offline_detail(lang),
                        )
                        .await;
                    });
                    continue;
                }
                let Some(device) = snap.selected_device().cloned() else {
                    let n = Arc::clone(&notifier);
                    tokio::spawn(async move {
                        n.notify_error(
                            i18n::notify_no_device_title(lang),
                            i18n::notify_no_device_detail(lang),
                        )
                        .await;
                    });
                    continue;
                };
                spawn_transfer(
                    Arc::clone(&backend),
                    Arc::clone(&notifier),
                    Arc::clone(&shared_language),
                    device,
                    TransferPayload::Files {
                        files,
                        skipped_dirs,
                    },
                );
            }
            BackendCommand::SendUrl { url } => {
                let snap = selection.snapshot();
                if !snap.daemon_available {
                    let n = Arc::clone(&notifier);
                    tokio::spawn(async move {
                        n.notify_error(
                            i18n::notify_daemon_offline_title(lang),
                            i18n::notify_daemon_offline_detail(lang),
                        )
                        .await;
                    });
                    continue;
                }
                let Some(device) = snap.selected_device().cloned() else {
                    let n = Arc::clone(&notifier);
                    tokio::spawn(async move {
                        n.notify_error(
                            i18n::notify_no_device_title(lang),
                            i18n::notify_no_device_detail(lang),
                        )
                        .await;
                    });
                    continue;
                };
                spawn_transfer(
                    Arc::clone(&backend),
                    Arc::clone(&notifier),
                    Arc::clone(&shared_language),
                    device,
                    TransferPayload::Url(url),
                );
            }
        }
    }
}

/// Spawns a detached transfer task on Tokio so closing/collapsing the overlay never interrupts sending.
pub fn spawn_transfer(
    backend: Arc<dyn TransferBackend>,
    notifier: Arc<Notifier>,
    shared_language: Arc<SharedLanguage>,
    device: DeviceInfo,
    payload: TransferPayload,
) {
    tokio::spawn(async move {
        let lang = shared_language.get();
        let summary = match &payload {
            TransferPayload::Files {
                files,
                skipped_dirs,
            } => i18n::format_files_summary_i18n(lang, files, *skipped_dirs),
            TransferPayload::Url(url) => url.clone(),
        };
        notifier.notify_sending(&device.name, &summary).await;

        let result = match payload {
            TransferPayload::Files { files, .. } => backend.send_files(&device, files).await,
            TransferPayload::Url(url) => backend.send_url(&device, url).await,
        };

        match result {
            Ok(ok) => {
                info!(
                    "Đã chuyển sang {} ({}): {}",
                    ok.device.name, ok.device.id, summary
                );
                notifier.notify_success(&ok.device.name, &summary).await;
            }
            Err(err) => {
                error!("Gửi sang {} thất bại: {err}", device.name);
                notifier
                    .notify_error(i18n::notify_transfer_failed_title(lang), &err.to_string())
                    .await;
            }
        }
    });
}

fn is_unknown_method(err: &ZbusError) -> bool {
    matches!(
        err,
        ZbusError::FDO(inner) if matches!(inner.as_ref(), fdo::Error::UnknownMethod(_))
    )
}

fn classify_dbus_error(err: ZbusError) -> TransferError {
    match &err {
        ZbusError::FDO(inner) => match inner.as_ref() {
            fdo::Error::ServiceUnknown(_)
            | fdo::Error::NameHasNoOwner(_)
            | fdo::Error::TimedOut(_) => TransferError::DaemonUnavailable(
                "Daemon KDE Connect chưa chạy hoặc chưa sẵn sàng trên D-Bus.".to_owned(),
            ),
            _ => {
                warn!("Lỗi FDO từ KDE Connect: {err}");
                TransferError::Dbus(err.to_string())
            }
        },
        ZbusError::InputOutput(_) | ZbusError::Address(_) | ZbusError::Handshake(_) => {
            TransferError::DaemonUnavailable(
                "Không kết nối được phiên D-Bus / KDE Connect.".to_owned(),
            )
        }
        _ => TransferError::Dbus(err.to_string()),
    }
}
