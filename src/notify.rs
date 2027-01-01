use std::collections::HashMap;
use std::sync::Arc;

use tokio::sync::RwLock;
use tracing::{debug, warn};
use zbus::{Connection, Variant};

use crate::i18n::{self, SharedLanguage};

const NOTIFY_BUS: &str = "org.freedesktop.Notifications";
const NOTIFY_PATH: &str = "/org/freedesktop/Notifications";
const NOTIFY_IFACE: &str = "org.freedesktop.Notifications";
const DEFAULT_TIMEOUT_MS: i32 = 4500;

pub struct Notifier {
    connection: RwLock<Option<Connection>>,
    language: Arc<SharedLanguage>,
}

impl Notifier {
    pub fn new(language: Arc<SharedLanguage>) -> Self {
        Self {
            connection: RwLock::new(None),
            language,
        }
    }

    async fn session_connection(&self) -> Result<Connection, String> {
        {
            let guard = self.connection.read().await;
            if let Some(conn) = guard.as_ref() {
                return Ok(conn.clone());
            }
        }

        let conn = Connection::session()
            .await
            .map_err(|err| format!("Không kết nối được session D-Bus: {err}"))?;
        let mut guard = self.connection.write().await;
        if let Some(existing) = guard.as_ref() {
            return Ok(existing.clone());
        }
        *guard = Some(conn.clone());
        Ok(conn)
    }

    pub async fn send_notification(
        &self,
        summary: &str,
        body: &str,
        icon: &str,
        timeout_ms: i32,
    ) -> Result<u32, String> {
        let conn = self.session_connection().await?;
        let actions: Vec<&str> = Vec::new();
        let hints: HashMap<&str, Variant<'_>> = HashMap::new();

        let reply = conn
            .call_method(
                Some(NOTIFY_BUS),
                NOTIFY_PATH,
                Some(NOTIFY_IFACE),
                "Notify",
                &(
                    "PhoneDrop",
                    0u32,
                    icon,
                    summary,
                    body,
                    actions,
                    hints,
                    timeout_ms,
                ),
            )
            .await
            .map_err(|err| format!("Gọi org.freedesktop.Notifications.Notify thất bại: {err}"))?;

        reply
            .body()
            .deserialize::<u32>()
            .map_err(|err| format!("Không đọc được notification ID: {err}"))
    }

    pub async fn notify_sending(&self, device_name: &str, summary: &str) {
        let lang = self.language.get();
        let title = i18n::notify_sending_title(lang);
        let body = i18n::notify_sending_body(lang, device_name, summary);
        if let Err(err) = self
            .send_notification(title, &body, "document-send-symbolic", 3000)
            .await
        {
            warn!("Không thể gửi thông báo hệ thống: {err}");
        } else {
            debug!("Đã gửi notification đang gửi: {body}");
        }
    }

    pub async fn notify_success(&self, device_name: &str, summary: &str) {
        let lang = self.language.get();
        let title = i18n::notify_success_title(lang);
        let body = i18n::notify_success_body(lang, device_name, summary);
        if let Err(err) = self
            .send_notification(title, &body, "phone-symbolic", DEFAULT_TIMEOUT_MS)
            .await
        {
            warn!("Không thể gửi thông báo hệ thống: {err}");
        }
    }

    pub async fn notify_error(&self, title: &str, detail: &str) {
        let summary = format!("PhoneDrop — {title}");
        if let Err(err) = self
            .send_notification(&summary, detail, "dialog-error-symbolic", 5500)
            .await
        {
            warn!("Không thể gửi thông báo lỗi: {err}");
        }
    }

    pub async fn notify_invalid_content(&self, detail: &str) {
        let lang = self.language.get();
        let title = i18n::notify_invalid_title(lang);
        if let Err(err) = self
            .send_notification(title, detail, "dialog-warning-symbolic", DEFAULT_TIMEOUT_MS)
            .await
        {
            warn!("Không thể gửi thông báo cảnh báo: {err}");
        }
    }
}
