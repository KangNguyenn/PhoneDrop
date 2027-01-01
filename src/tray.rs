use std::sync::{Arc, RwLock};
use std::time::Duration;

use async_channel::Sender;
use ksni::menu::{MenuItem, RadioGroup, RadioItem, StandardItem};
use ksni::{ToolTip, Tray, TrayMethods};
use tokio::sync::{mpsc, watch};
use tracing::{debug, info, warn};

use crate::i18n::{self, Language, SharedLanguage};
use crate::ipc::{DaemonStatusState, UiCommand};
use crate::kdeconnect::{DeviceInfo, TransferBackend, TransferError};

const DEVICE_REFRESH_INTERVAL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeviceSnapshot {
    pub devices: Vec<DeviceInfo>,
    pub selected_id: Option<String>,
    pub daemon_available: bool,
}

impl DeviceSnapshot {
    pub fn selected_device(&self) -> Option<&DeviceInfo> {
        let selected_id = self.selected_id.as_deref()?;
        self.devices.iter().find(|dev| dev.id == selected_id)
    }

    pub fn selected_index(&self) -> usize {
        let Some(selected_id) = self.selected_id.as_deref() else {
            return 0;
        };
        self.devices
            .iter()
            .position(|dev| dev.id == selected_id)
            .unwrap_or(0)
    }

    fn status_text(&self, lang: Language) -> String {
        if !self.daemon_available {
            i18n::overlay_daemon_offline_title(lang).to_owned()
        } else if let Some(dev) = self.selected_device() {
            i18n::overlay_send_to(lang, &dev.name)
        } else {
            i18n::overlay_no_device_title(lang).to_owned()
        }
    }
}

pub struct DeviceSelectionState {
    inner: RwLock<DeviceSnapshot>,
}

impl DeviceSelectionState {
    pub fn new() -> Self {
        Self {
            inner: RwLock::new(DeviceSnapshot::default()),
        }
    }

    pub fn snapshot(&self) -> DeviceSnapshot {
        self.inner.read().expect("device state lock").clone()
    }

    pub fn apply_device_list(
        &self,
        result: Result<Vec<DeviceInfo>, TransferError>,
    ) -> DeviceSnapshot {
        let mut guard = self.inner.write().expect("device state lock");
        match result {
            Ok(devices) => {
                guard.daemon_available = true;
                let keep_selected = guard
                    .selected_id
                    .as_deref()
                    .is_some_and(|id| devices.iter().any(|dev| dev.id == id));
                if !keep_selected {
                    guard.selected_id = devices.first().map(|dev| dev.id.clone());
                }
                guard.devices = devices;
            }
            Err(TransferError::DaemonUnavailable(_)) => {
                guard.daemon_available = false;
                guard.devices.clear();
                guard.selected_id = None;
            }
            Err(err) => {
                warn!("Không cập nhật được danh sách thiết bị KDE Connect: {err}");
            }
        }
        guard.clone()
    }

    pub fn select_by_index(&self, idx: usize) -> Option<DeviceInfo> {
        let mut guard = self.inner.write().expect("device state lock");
        let dev = guard.devices.get(idx)?.clone();
        guard.selected_id = Some(dev.id.clone());
        Some(dev)
    }
}

impl Default for DeviceSelectionState {
    fn default() -> Self {
        Self::new()
    }
}

struct PhoneDropTray {
    snapshot: DeviceSnapshot,
    language: Language,
    selection: Arc<DeviceSelectionState>,
    status: Arc<DaemonStatusState>,
    ui_tx: Sender<UiCommand>,
    refresh_tx: mpsc::UnboundedSender<()>,
}

impl Tray for PhoneDropTray {
    fn id(&self) -> String {
        "phonedrop".to_owned()
    }

    fn icon_name(&self) -> String {
        "phone-symbolic".to_owned()
    }

    fn title(&self) -> String {
        "PhoneDrop".to_owned()
    }

    fn tool_tip(&self) -> ToolTip {
        ToolTip {
            icon_name: "phone-symbolic".to_owned(),
            title: "PhoneDrop".to_owned(),
            description: self.snapshot.status_text(self.language),
            ..Default::default()
        }
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        let lang = self.language;
        let mut items = Vec::new();

        items.push(
            StandardItem {
                label: self.snapshot.status_text(lang),
                enabled: false,
                ..Default::default()
            }
            .into(),
        );

        if !self.snapshot.devices.is_empty() {
            items.push(MenuItem::Separator);
            let options = self
                .snapshot
                .devices
                .iter()
                .map(|dev| RadioItem {
                    label: dev.name.clone(),
                    ..Default::default()
                })
                .collect();

            items.push(
                RadioGroup {
                    selected: self.snapshot.selected_index(),
                    select: Box::new(|this: &mut Self, idx, _| {
                        if let Some(dev) = this.selection.select_by_index(idx) {
                            this.snapshot = this.selection.snapshot();
                            this.status.set_selected_device(Some(dev.name.clone()));
                            let _ = this.ui_tx.try_send(UiCommand::UpdateDeviceStatus {
                                daemon_available: this.snapshot.daemon_available,
                                selected_device: Some(dev.clone()),
                            });
                            info!(
                                "Đã chọn thiết bị nhận mặc định: {} ({})",
                                dev.name, dev.id
                            );
                        }
                    }),
                    options,
                }
                .into(),
            );
        }

        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: i18n::tray_refresh(lang).to_owned(),
                icon_name: "view-refresh-symbolic".to_owned(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.refresh_tx.send(());
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: i18n::tray_toggle_overlay(lang).to_owned(),
                icon_name: "document-send-symbolic".to_owned(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.ui_tx.try_send(UiCommand::Toggle);
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(
            StandardItem {
                label: i18n::tray_settings(lang).to_owned(),
                icon_name: "preferences-system-symbolic".to_owned(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.ui_tx.try_send(UiCommand::OpenSettings);
                }),
                ..Default::default()
            }
            .into(),
        );
        items.push(MenuItem::Separator);
        items.push(
            StandardItem {
                label: i18n::tray_quit(lang).to_owned(),
                icon_name: "application-exit-symbolic".to_owned(),
                activate: Box::new(|this: &mut Self, _| {
                    let _ = this.ui_tx.try_send(UiCommand::Quit);
                }),
                ..Default::default()
            }
            .into(),
        );

        items
    }
}

pub struct TrayWatcherParams {
    pub backend: Arc<dyn TransferBackend>,
    pub selection: Arc<DeviceSelectionState>,
    pub status: Arc<DaemonStatusState>,
    pub shared_language: Arc<SharedLanguage>,
    pub ui_tx: Sender<UiCommand>,
    pub refresh_tx: mpsc::UnboundedSender<()>,
    pub refresh_rx: mpsc::UnboundedReceiver<()>,
    pub shutdown_rx: watch::Receiver<bool>,
}

pub async fn run_tray_and_device_watcher(params: TrayWatcherParams) {
    let TrayWatcherParams {
        backend,
        selection,
        status,
        shared_language,
        ui_tx,
        refresh_tx,
        mut refresh_rx,
        mut shutdown_rx,
    } = params;
    let initial_result = backend.list_reachable_paired_devices().await;
    let mut last_snapshot = selection.apply_device_list(initial_result);
    let mut last_lang = shared_language.get();
    status.set_selected_device(last_snapshot.selected_device().map(|d| d.name.clone()));
    let _ = ui_tx
        .send(UiCommand::UpdateDeviceStatus {
            daemon_available: last_snapshot.daemon_available,
            selected_device: last_snapshot.selected_device().cloned(),
        })
        .await;
    log_snapshot_change(&last_snapshot);

    let tray = PhoneDropTray {
        snapshot: last_snapshot.clone(),
        language: last_lang,
        selection: Arc::clone(&selection),
        status: Arc::clone(&status),
        ui_tx: ui_tx.clone(),
        refresh_tx,
    };

    let tray_handle = match tray.spawn().await {
        Ok(handle) => {
            info!("System Tray (StatusNotifierItem) đã khởi tạo");
            Some(handle)
        }
        Err(err) => {
            warn!(
                "Không thể đăng ký System Tray (StatusNotifierItem): {err}. Daemon vẫn tiếp tục chạy."
            );
            None
        }
    };

    let mut ticker = tokio::time::interval(DEVICE_REFRESH_INTERVAL);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    ticker.tick().await;

    loop {
        tokio::select! {
            _ = ticker.tick() => {}
            maybe_req = refresh_rx.recv() => {
                if maybe_req.is_none() {
                    break;
                }
                debug!("Làm mới System Tray / danh sách thiết bị KDE Connect");
            }
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    break;
                }
            }
        }

        let res = backend.list_reachable_paired_devices().await;
        let next_snapshot = selection.apply_device_list(res);
        let next_lang = shared_language.get();

        let snapshot_changed = next_snapshot != last_snapshot;
        let lang_changed = next_lang != last_lang;

        if snapshot_changed {
            last_snapshot = next_snapshot.clone();
            status.set_selected_device(last_snapshot.selected_device().map(|d| d.name.clone()));
            let _ = ui_tx
                .send(UiCommand::UpdateDeviceStatus {
                    daemon_available: last_snapshot.daemon_available,
                    selected_device: last_snapshot.selected_device().cloned(),
                })
                .await;
            log_snapshot_change(&last_snapshot);
        }

        if snapshot_changed || lang_changed {
            last_lang = next_lang;
            if let Some(ref handle) = tray_handle {
                let updated = last_snapshot.clone();
                handle
                    .update(move |tray: &mut PhoneDropTray| {
                        tray.snapshot = updated;
                        tray.language = next_lang;
                    })
                    .await;
            }
        }
    }

    if let Some(handle) = tray_handle {
        handle.shutdown().await;
        debug!("Đã tắt System Tray gọn gàng");
    }
}

fn log_snapshot_change(snapshot: &DeviceSnapshot) {
    if !snapshot.daemon_available {
        info!("KDE Connect: daemon chưa chạy hoặc không truy cập được");
    } else if let Some(dev) = snapshot.selected_device() {
        info!(
            "KDE Connect: {} thiết bị trực tuyến — mặc định chọn \"{}\" ({})",
            snapshot.devices.len(),
            dev.name,
            dev.id
        );
    } else {
        info!("KDE Connect: chưa có thiết bị nào đã ghép đôi và trực tuyến");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(id: &str, name: &str) -> DeviceInfo {
        DeviceInfo {
            id: id.into(),
            name: name.into(),
        }
    }

    #[test]
    fn auto_selects_first_and_preserves_manual_choice() {
        let state = DeviceSelectionState::new();
        let snap1 = state.apply_device_list(Ok(vec![dev("a", "Phone A"), dev("b", "Phone B")]));
        assert!(snap1.daemon_available);
        assert_eq!(snap1.selected_id.as_deref(), Some("a"));

        let chosen = state.select_by_index(1).expect("select second");
        assert_eq!(chosen.id, "b");

        let snap2 = state.apply_device_list(Ok(vec![
            dev("a", "Phone A"),
            dev("b", "Phone B"),
            dev("c", "Phone C"),
        ]));
        assert_eq!(snap2.selected_id.as_deref(), Some("b"));
    }

    #[test]
    fn falls_back_when_selected_device_goes_offline() {
        let state = DeviceSelectionState::new();
        state.apply_device_list(Ok(vec![dev("a", "Phone A"), dev("b", "Phone B")]));
        state.select_by_index(1);

        let snap = state.apply_device_list(Ok(vec![dev("a", "Phone A")]));
        assert_eq!(snap.selected_id.as_deref(), Some("a"));
    }

    #[test]
    fn clears_state_when_daemon_unavailable() {
        let state = DeviceSelectionState::new();
        state.apply_device_list(Ok(vec![dev("a", "Phone A")]));

        let err = TransferError::DaemonUnavailable("offline".into());
        let snap = state.apply_device_list(Err(err));
        assert!(!snap.daemon_available);
        assert!(snap.devices.is_empty());
        assert_eq!(snap.selected_id, None);
    }
}
