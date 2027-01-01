use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gtk4::cairo;
use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, CssProvider, DrawingArea,
    DropControllerMotion, DropTargetAsync, EventControllerKey, GestureClick, Grid, Label,
    Orientation,
};
use gtk4_layer_shell::{Edge, KeyboardMode, Layer, LayerShell};
use tokio::sync::mpsc::UnboundedSender;
use tracing::{debug, info, warn};

use crate::config::{Config, EdgePosition, PersistedSettings};
use crate::i18n::{self, Language};
use crate::ipc::DaemonStatusState;
use crate::kdeconnect::{BackendCommand, DeviceInfo};
use crate::ui::drop_parser::{self, ParsedDrop};

const COLLAPSE_DEBOUNCE_MS: u64 = 60;
const FALLBACK_MONITOR_WIDTH: i32 = 1920;
const FALLBACK_MONITOR_HEIGHT: i32 = 1080;
const MIN_SENSOR_SPAN_PX: i32 = 120;

const OVERLAY_CSS: &str = r#"
window.phonedrop-sensor-window,
.phonedrop-sensor-strip {
    background-color: rgba(0, 0, 0, 0.004);
    min-width: 1px;
    min-height: 1px;
    margin: 0;
    padding: 0;
    border: none;
    box-shadow: none;
}

window.phonedrop-window {
    background-color: transparent;
}

.phonedrop-zone-outer {
    background-color: transparent;
    border: none;
    margin: 0;
    padding: 0;
}

.phonedrop-card {
    margin: 12px;
    border-radius: 16px;
    transition: background-color 110ms ease, border-color 110ms ease;
}

.phonedrop-cancel-card {
    background-color: rgba(30, 14, 16, 0.58);
    border: 2px solid rgba(239, 68, 68, 0.85);
}

.phonedrop-cancel-card.drag-hover {
    background-color: rgba(185, 28, 28, 0.42);
    border: 3px solid #fca5a5;
}

.phonedrop-cancel-label {
    color: #ef4444;
    font-size: 28px;
    font-weight: 700;
}

.phonedrop-cancel-card.drag-hover .phonedrop-cancel-label {
    color: #fee2e2;
}

.phonedrop-cancel-subtitle {
    color: rgba(254, 202, 202, 0.85);
    font-size: 14px;
}

.phonedrop-send-card {
    background-color: rgba(15, 23, 42, 0.68);
    border: 2px solid rgba(148, 163, 184, 0.85);
}

.phonedrop-send-card.device-warning {
    border-color: rgba(245, 158, 11, 0.90);
}

.phonedrop-send-card.drag-hover {
    background-color: rgba(14, 116, 144, 0.56);
    border: 3px solid #38bdf8;
}

.phonedrop-send-title {
    color: #f8fafc;
    font-size: 20px;
    font-weight: 700;
}

.phonedrop-send-subtitle {
    color: rgba(226, 232, 240, 0.85);
    font-size: 13px;
}
"#;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OverlayMode {
    SensorStrip,
    Expanded { via_ipc: bool },
}

struct OverlayInner {
    app: Application,
    sensor_window: Option<ApplicationWindow>,
    overlay_window: ApplicationWindow,
    grid: Grid,
    send_zone: GtkBox,
    cancel_zone: GtkBox,
    send_card: GtkBox,
    send_icon: DrawingArea,
    send_title_label: Label,
    send_subtitle_label: Label,
    cancel_card: GtkBox,
    cancel_title_label: Label,
    cancel_subtitle_label: Label,
    sensor_motion: Option<DropControllerMotion>,
    overlay_motion: DropControllerMotion,
    config: Config,
    status: Arc<DaemonStatusState>,
    backend_tx: UnboundedSender<BackendCommand>,
    layer_shell_active: bool,
    mode: OverlayMode,
    daemon_available: bool,
    selected_device: Option<DeviceInfo>,
    device_status_received: bool,
    sensor_pointer_inside: bool,
    send_zone_pointer_inside: bool,
    window_saw_drag: bool,
    drop_in_flight: bool,
    dwell_timer: Option<glib::SourceId>,
    collapse_timer: Option<glib::SourceId>,
}

#[derive(Clone)]
pub struct OverlayController {
    inner: Rc<RefCell<OverlayInner>>,
}

impl OverlayController {
    pub fn build(
        app: &Application,
        config: Config,
        status: Arc<DaemonStatusState>,
        backend_tx: UnboundedSender<BackendCommand>,
    ) -> Self {
        install_css();

        let layer_shell_active = gtk4_layer_shell::is_supported();
        status.set_layer_shell_active(layer_shell_active);

        let overlay_window = ApplicationWindow::builder()
            .application(app)
            .title("PhoneDrop")
            .decorated(false)
            .hide_on_close(true)
            .build();
        overlay_window.add_css_class("phonedrop-window");

        if layer_shell_active {
            overlay_window.init_layer_shell();
            overlay_window.set_namespace(Some("phonedrop-overlay"));
            overlay_window.set_layer(Layer::Overlay);
            overlay_window.set_anchor(Edge::Top, true);
            overlay_window.set_anchor(Edge::Bottom, true);
            overlay_window.set_anchor(Edge::Left, true);
            overlay_window.set_anchor(Edge::Right, true);
            overlay_window.set_exclusive_zone(-1);
            overlay_window.set_keyboard_mode(KeyboardMode::None);
            info!(
                "gtk4-layer-shell: supported = true (2-surface mode: edge={}, delay_ms={})",
                config.edge, config.edge_delay_ms
            );
        } else {
            warn!(
                "gtk4-layer-shell: supported = false — fallback cửa sổ XDG toàn màn hình (dùng `phonedrop toggle|show|hide`)"
            );
        }

        let grid = Grid::builder()
            .hexpand(true)
            .vexpand(true)
            .margin_top(0)
            .margin_bottom(0)
            .margin_start(0)
            .margin_end(0)
            .row_spacing(0)
            .column_spacing(0)
            .build();

        let (send_zone, send_card, send_icon, send_title_label, send_subtitle_label) =
            build_send_zone(config.language);
        let (cancel_zone, cancel_card, cancel_title_label, cancel_subtitle_label) =
            build_cancel_zone(config.language);
        attach_zones(&grid, config.edge, &send_zone, &cancel_zone);
        grid.set_opacity(config.overlay_opacity);
        overlay_window.set_child(Some(&grid));

        let overlay_motion = DropControllerMotion::new();
        overlay_window.add_controller(overlay_motion.clone());

        let (sensor_window, sensor_box, sensor_motion) =
            if layer_shell_active && config.edge != EdgePosition::None {
                let (win, strip, motion) = build_sensor_window(app, &config);
                (Some(win), Some(strip), Some(motion))
            } else {
                (None, None, None)
            };

        let inner = Rc::new(RefCell::new(OverlayInner {
            app: app.clone(),
            sensor_window: sensor_window.clone(),
            overlay_window: overlay_window.clone(),
            grid,
            send_zone: send_zone.clone(),
            cancel_zone: cancel_zone.clone(),
            send_card: send_card.clone(),
            send_icon: send_icon.clone(),
            send_title_label,
            send_subtitle_label,
            cancel_card: cancel_card.clone(),
            cancel_title_label,
            cancel_subtitle_label,
            sensor_motion: sensor_motion.clone(),
            overlay_motion: overlay_motion.clone(),
            config,
            status,
            backend_tx,
            layer_shell_active,
            mode: OverlayMode::SensorStrip,
            daemon_available: false,
            selected_device: None,
            device_status_received: false,
            sensor_pointer_inside: false,
            send_zone_pointer_inside: false,
            window_saw_drag: false,
            drop_in_flight: false,
            dwell_timer: None,
            collapse_timer: None,
        }));

        let controller = Self { inner };

        controller.wire_send_icon_drawing(&send_icon);
        controller.wire_send_drop_target(&send_zone);
        controller.wire_cancel_drop_target(&cancel_zone);
        controller.wire_cancel_click_to_close(&cancel_zone);
        controller.wire_escape_key_to_close(&overlay_window);
        controller.wire_overlay_drop_motion(&overlay_motion);

        if let (Some(win), Some(strip), Some(motion)) = (sensor_window, sensor_box, sensor_motion) {
            controller.wire_sensor_drop_target(&strip);
            controller.wire_sensor_drop_motion(&motion);
            win.present();
        }

        // Keep overlay_window unmapped when idle so it can never block input on the desktop.
        overlay_window.set_visible(false);

        controller
    }

    pub fn current_settings(&self) -> PersistedSettings {
        let inner = self.inner.borrow();
        PersistedSettings {
            edge: inner.config.edge,
            edge_delay_ms: inner.config.edge_delay_ms,
            overlay_opacity: inner.config.overlay_opacity,
            language: inner.config.language,
        }
    }

    pub fn update_device_status(
        &self,
        daemon_available: bool,
        selected_device: Option<DeviceInfo>,
    ) {
        let mut inner = self.inner.borrow_mut();
        inner.daemon_available = daemon_available;
        inner.selected_device = selected_device;
        inner.device_status_received = true;
        refresh_overlay_texts(&inner);
    }

    pub fn apply_settings(&self, settings: PersistedSettings) {
        let new_edge = settings.edge;
        let new_delay_ms = settings.edge_delay_ms;
        let new_opacity = settings.overlay_opacity;
        let new_language = settings.language;

        let (edge_changed, old_sensor, maybe_new_sensor) = {
            let mut inner = self.inner.borrow_mut();
            let edge_changed = inner.config.edge != new_edge;
            inner.config.edge = new_edge;
            inner.config.edge_delay_ms = new_delay_ms;
            inner.config.overlay_opacity = new_opacity;
            inner.config.language = new_language;
            inner.status.update_settings(new_edge, new_delay_ms);

            inner.grid.set_opacity(new_opacity);
            refresh_overlay_texts(&inner);

            if !edge_changed {
                (false, None, None)
            } else {
                cancel_timer(&mut inner.dwell_timer);
                inner.sensor_pointer_inside = false;

                // Re-attach 25% Send / 75% Cancel layout to match the new trigger edge.
                inner.grid.remove(&inner.send_zone);
                inner.grid.remove(&inner.cancel_zone);
                inner.grid.set_row_homogeneous(false);
                inner.grid.set_column_homogeneous(false);
                attach_zones(&inner.grid, new_edge, &inner.send_zone, &inner.cancel_zone);

                let old_sensor = inner.sensor_window.take();
                inner.sensor_motion = None;

                let new_sensor = if inner.layer_shell_active && new_edge != EdgePosition::None {
                    let (win, strip, motion) = build_sensor_window(&inner.app, &inner.config);
                    inner.sensor_window = Some(win.clone());
                    inner.sensor_motion = Some(motion.clone());
                    Some((win, strip, motion))
                } else {
                    None
                };

                (true, old_sensor, new_sensor)
            }
        };

        if let Some(old_win) = old_sensor {
            old_win.close();
        }
        if let Some((new_win, strip, motion)) = maybe_new_sensor {
            self.wire_sensor_drop_target(&strip);
            self.wire_sensor_drop_motion(&motion);
            new_win.present();
        }

        info!(
            "Đã áp dụng cài đặt mới: edge={new_edge}, delay_ms={new_delay_ms}, opacity={new_opacity:.2}, lang={new_language}{}",
            if edge_changed {
                " (đã cập nhật dải cảm biến & bố cục 25%/75%)"
            } else {
                ""
            }
        );
    }

    pub fn show(&self, via_ipc: bool) {
        let (overlay_window, layer_shell_active) = {
            let mut inner = self.inner.borrow_mut();
            cancel_timer(&mut inner.dwell_timer);
            cancel_timer(&mut inner.collapse_timer);
            inner.mode = OverlayMode::Expanded { via_ipc };
            inner.window_saw_drag = false;
            inner.status.set_expanded(true);
            if inner.layer_shell_active {
                sync_send_hover_style(&inner);
            }
            (inner.overlay_window.clone(), inner.layer_shell_active)
        };

        if layer_shell_active {
            let kb_mode = if via_ipc {
                KeyboardMode::OnDemand
            } else {
                KeyboardMode::None
            };
            overlay_window.set_keyboard_mode(kb_mode);
            overlay_window.set_visible(true);
        } else {
            overlay_window.set_visible(true);
            overlay_window.fullscreen();
        }

        info!(
            "Overlay mở (nguồn={})",
            if via_ipc { "IPC" } else { "edge-sensor" }
        );
    }

    pub fn hide(&self) {
        self.collapse();
    }

    pub fn toggle(&self) {
        let is_expanded = matches!(self.inner.borrow().mode, OverlayMode::Expanded { .. });
        if is_expanded {
            self.hide();
        } else {
            self.show(true);
        }
    }

    pub fn close_window(&self) {
        let (overlay_window, sensor_window) = {
            let mut inner = self.inner.borrow_mut();
            cancel_timer(&mut inner.dwell_timer);
            cancel_timer(&mut inner.collapse_timer);
            (inner.overlay_window.clone(), inner.sensor_window.clone())
        };
        overlay_window.set_hide_on_close(false);
        overlay_window.close();
        if let Some(sensor) = sensor_window {
            sensor.close();
        }
    }

    fn collapse(&self) {
        let (overlay_window, layer_shell_active) = {
            let mut inner = self.inner.borrow_mut();
            cancel_timer(&mut inner.dwell_timer);
            cancel_timer(&mut inner.collapse_timer);
            inner.mode = OverlayMode::SensorStrip;
            inner.window_saw_drag = false;
            inner.sensor_pointer_inside = false;
            inner.send_zone_pointer_inside = false;
            inner.send_card.remove_css_class("drag-hover");
            inner.cancel_card.remove_css_class("drag-hover");
            inner.send_icon.queue_draw();
            inner.status.set_expanded(false);
            (inner.overlay_window.clone(), inner.layer_shell_active)
        };

        // Call GTK visibility / layer-shell methods strictly AFTER releasing the RefCell
        // borrow, because unmapping triggers drag-leave / motion-leave signals synchronously.
        if layer_shell_active {
            overlay_window.set_keyboard_mode(KeyboardMode::None);
        }
        overlay_window.set_visible(false);

        debug!("Overlay thu gọn (unmapped) về dải cảm biến");
    }

    fn schedule_collapse_check(&self) {
        let mut inner = self.inner.borrow_mut();
        cancel_timer(&mut inner.collapse_timer);

        let should_debounce = match inner.mode {
            OverlayMode::Expanded { via_ipc } => !via_ipc || inner.window_saw_drag,
            OverlayMode::SensorStrip => false,
        };
        if !should_debounce {
            return;
        }

        let ctrl_timer = self.clone();
        let source_id =
            glib::timeout_add_local_once(Duration::from_millis(COLLAPSE_DEBOUNCE_MS), move || {
                let should_collapse = {
                    let mut inner = ctrl_timer.inner.borrow_mut();
                    inner.collapse_timer = None;
                    let sensor_has_pointer = inner
                        .sensor_motion
                        .as_ref()
                        .is_some_and(|m| m.contains_pointer());
                    if inner.drop_in_flight
                        || inner.overlay_motion.contains_pointer()
                        || sensor_has_pointer
                        || inner.sensor_pointer_inside
                        || inner.send_zone_pointer_inside
                    {
                        false
                    } else {
                        match inner.mode {
                            OverlayMode::Expanded { via_ipc } => !via_ipc || inner.window_saw_drag,
                            OverlayMode::SensorStrip => false,
                        }
                    }
                };

                if should_collapse {
                    info!(
                        "[HỦY] Phiên kéo-thả đã hủy hoặc rời khỏi lớp phủ — thu gọn về dải cảm biến"
                    );
                    ctrl_timer.collapse();
                }
            });
        inner.collapse_timer = Some(source_id);
    }

    fn handle_send_drop(&self, drop: &gdk::Drop) {
        let (is_expanded, accepted_action) = {
            let mut inner = self.inner.borrow_mut();
            cancel_timer(&mut inner.dwell_timer);
            cancel_timer(&mut inner.collapse_timer);
            inner.sensor_pointer_inside = false;
            inner.send_zone_pointer_inside = false;
            sync_send_hover_style(&inner);
            let expanded = matches!(inner.mode, OverlayMode::Expanded { .. });
            if expanded {
                inner.drop_in_flight = true;
            }
            (expanded, negotiate_action(drop))
        };

        if !is_expanded {
            drop.finish(gdk::DragAction::empty());
            debug!("Nhả chuột trên dải cảm biến trước khi hết dwell delay — bỏ qua");
            return;
        }

        let drop_owned = drop.clone();
        let ctrl_done = self.clone();
        let (backend_tx, lang) = {
            let inner = self.inner.borrow();
            (inner.backend_tx.clone(), inner.config.language)
        };
        glib::spawn_future_local(async move {
            let parsed = drop_parser::read_and_parse_drop(&drop_owned).await;
            match parsed {
                ParsedDrop::Files {
                    files,
                    skipped_dirs,
                } => {
                    drop_owned.finish(accepted_action);
                    info!(
                        "[GỬI FILE] Tiếp nhận {} file (bỏ qua {} thư mục): {:?}",
                        files.len(),
                        skipped_dirs,
                        files
                    );
                    let _ = backend_tx.send(BackendCommand::SendFiles {
                        files,
                        skipped_dirs,
                    });
                }
                ParsedDrop::Url(url) => {
                    drop_owned.finish(accepted_action);
                    info!("[GỬI URL] Tiếp nhận liên kết: {url}");
                    let _ = backend_tx.send(BackendCommand::SendUrl { url });
                }
                ParsedDrop::RejectedAllDirectories { skipped_dirs } => {
                    drop_owned.finish(gdk::DragAction::empty());
                    warn!(
                        "[TỪ CHỐI] Không có file thường hợp lệ (đã bỏ qua {skipped_dirs} thư mục)"
                    );
                    let _ = backend_tx.send(BackendCommand::NotifyInvalidContent {
                        detail: i18n::notify_dirs_only_detail(lang, skipped_dirs),
                    });
                }
                ParsedDrop::RejectedPlainText { preview } => {
                    drop_owned.finish(gdk::DragAction::empty());
                    warn!("[TỪ CHỐI] Văn bản thuần không phải URL http/https: {preview:?}");
                    let _ = backend_tx.send(BackendCommand::NotifyInvalidContent {
                        detail: i18n::notify_plain_text_detail(lang).to_owned(),
                    });
                }
                ParsedDrop::RejectedUnsupported { reason } => {
                    drop_owned.finish(gdk::DragAction::empty());
                    warn!("[TỪ CHỐI] Nội dung kéo-thả không được hỗ trợ: {reason}");
                    let _ = backend_tx.send(BackendCommand::NotifyInvalidContent { detail: reason });
                }
            }

            ctrl_done.inner.borrow_mut().drop_in_flight = false;
            ctrl_done.collapse();
        });
    }

    fn wire_send_icon_drawing(&self, area: &DrawingArea) {
        let ctrl = self.clone();
        area.set_draw_func(move |_area, cr, width, height| {
            let hovered = ctrl.inner.borrow().send_card.has_css_class("drag-hover");
            draw_send_wireframe_icon(cr, width as f64, height as f64, hovered);
        });
    }

    fn wire_sensor_drop_target(&self, sensor_box: &GtkBox) {
        let formats = build_send_content_formats();
        let target =
            DropTargetAsync::new(Some(formats), gdk::DragAction::COPY | gdk::DragAction::LINK);

        target.connect_accept(|_target, drop| {
            let ok = drop_parser::formats_have_supported_payload(&drop.formats());
            if !ok {
                debug!(
                    "Dải cảm biến bỏ qua phiên kéo không chứa MIME hợp lệ: {:?}",
                    drop.formats().mime_types()
                );
            }
            ok
        });

        let ctrl_enter = self.clone();
        target.connect_drag_enter(move |_target, drop, _x, _y| {
            if !drop_parser::formats_have_supported_payload(&drop.formats()) {
                return gdk::DragAction::empty();
            }

            let action = negotiate_action(drop);
            if action.is_empty() {
                return gdk::DragAction::empty();
            }

            let (should_schedule_dwell, delay_ms) = {
                let mut inner = ctrl_enter.inner.borrow_mut();
                inner.sensor_pointer_inside = true;
                cancel_timer(&mut inner.collapse_timer);

                match inner.mode {
                    OverlayMode::Expanded { .. } => {
                        sync_send_hover_style(&inner);
                        (false, 0)
                    }
                    OverlayMode::SensorStrip => {
                        cancel_timer(&mut inner.dwell_timer);
                        (true, inner.config.edge_delay_ms)
                    }
                }
            };

            if should_schedule_dwell {
                let ctrl_timer = ctrl_enter.clone();
                let source_id =
                    glib::timeout_add_local_once(Duration::from_millis(delay_ms), move || {
                        let expand_now = {
                            let mut inner = ctrl_timer.inner.borrow_mut();
                            inner.dwell_timer = None;
                            inner.sensor_pointer_inside
                                && matches!(inner.mode, OverlayMode::SensorStrip)
                        };
                        if expand_now {
                            ctrl_timer.show(false);
                        }
                    });
                ctrl_enter.inner.borrow_mut().dwell_timer = Some(source_id);
            }

            // Negotiate the drag action immediately so releasing the mouse right after the
            // dwell expansion drops straight onto the Send zone with 0px extra movement.
            action
        });

        let ctrl_motion = self.clone();
        target.connect_drag_motion(move |_target, drop, _x, _y| {
            let mut inner = ctrl_motion.inner.borrow_mut();
            inner.sensor_pointer_inside = true;
            cancel_timer(&mut inner.collapse_timer);
            sync_send_hover_style(&inner);
            negotiate_action(drop)
        });

        let ctrl_leave = self.clone();
        target.connect_drag_leave(move |_target, _drop| {
            let mut inner = ctrl_leave.inner.borrow_mut();
            inner.sensor_pointer_inside = false;
            cancel_timer(&mut inner.dwell_timer);
            sync_send_hover_style(&inner);
        });

        let ctrl_drop = self.clone();
        target.connect_drop(move |_target, drop, _x, _y| {
            ctrl_drop.handle_send_drop(drop);
            true
        });

        sensor_box.add_controller(target);
    }

    fn wire_send_drop_target(&self, send_zone: &GtkBox) {
        let formats = build_send_content_formats();
        let target =
            DropTargetAsync::new(Some(formats), gdk::DragAction::COPY | gdk::DragAction::LINK);

        target.connect_accept(|_target, drop| {
            let ok = drop_parser::formats_have_supported_payload(&drop.formats());
            if !ok {
                debug!(
                    "Vùng gửi bỏ qua phiên kéo không chứa MIME hợp lệ: {:?}",
                    drop.formats().mime_types()
                );
            }
            ok
        });

        let ctrl_enter = self.clone();
        target.connect_drag_enter(move |_target, drop, _x, _y| {
            if !drop_parser::formats_have_supported_payload(&drop.formats()) {
                return gdk::DragAction::empty();
            }
            let mut inner = ctrl_enter.inner.borrow_mut();
            inner.send_zone_pointer_inside = true;
            inner.window_saw_drag = true;
            cancel_timer(&mut inner.collapse_timer);
            sync_send_hover_style(&inner);
            negotiate_action(drop)
        });

        let ctrl_motion = self.clone();
        target.connect_drag_motion(move |_target, drop, _x, _y| {
            let mut inner = ctrl_motion.inner.borrow_mut();
            inner.send_zone_pointer_inside = true;
            inner.window_saw_drag = true;
            cancel_timer(&mut inner.collapse_timer);
            sync_send_hover_style(&inner);
            negotiate_action(drop)
        });

        let ctrl_leave = self.clone();
        target.connect_drag_leave(move |_target, _drop| {
            let mut inner = ctrl_leave.inner.borrow_mut();
            inner.send_zone_pointer_inside = false;
            sync_send_hover_style(&inner);
        });

        let ctrl_drop = self.clone();
        target.connect_drop(move |_target, drop, _x, _y| {
            ctrl_drop.handle_send_drop(drop);
            true
        });

        send_zone.add_controller(target);
    }

    fn wire_cancel_drop_target(&self, cancel_zone: &GtkBox) {
        let formats = build_cancel_content_formats();
        let target =
            DropTargetAsync::new(Some(formats), gdk::DragAction::COPY | gdk::DragAction::LINK);

        target.connect_accept(|_target, _drop| true);

        let ctrl_enter = self.clone();
        target.connect_drag_enter(move |_target, drop, _x, _y| {
            let mut inner = ctrl_enter.inner.borrow_mut();
            inner.window_saw_drag = true;
            cancel_timer(&mut inner.collapse_timer);
            if matches!(inner.mode, OverlayMode::Expanded { .. }) {
                inner.cancel_card.add_css_class("drag-hover");
                negotiate_action(drop)
            } else {
                gdk::DragAction::empty()
            }
        });

        let ctrl_motion = self.clone();
        target.connect_drag_motion(move |_target, drop, _x, _y| {
            let mut inner = ctrl_motion.inner.borrow_mut();
            inner.window_saw_drag = true;
            cancel_timer(&mut inner.collapse_timer);
            if matches!(inner.mode, OverlayMode::Expanded { .. }) {
                inner.cancel_card.add_css_class("drag-hover");
                negotiate_action(drop)
            } else {
                gdk::DragAction::empty()
            }
        });

        let ctrl_leave = self.clone();
        target.connect_drag_leave(move |_target, _drop| {
            ctrl_leave
                .inner
                .borrow()
                .cancel_card
                .remove_css_class("drag-hover");
        });

        let ctrl_drop = self.clone();
        target.connect_drop(move |_target, drop, _x, _y| {
            {
                let mut inner = ctrl_drop.inner.borrow_mut();
                cancel_timer(&mut inner.dwell_timer);
                cancel_timer(&mut inner.collapse_timer);
                inner.drop_in_flight = true;
                inner.cancel_card.remove_css_class("drag-hover");
            }
            // Signal empty drag action so the source never moves or deletes the original file.
            drop.finish(gdk::DragAction::empty());
            info!("[HỦY] Đã thả vào Vùng hủy (không gửi) — giữ nguyên dữ liệu gốc");

            // Defer unmapping until after GTK4 finishes unwinding connect_drop.
            let ctrl_collapse = ctrl_drop.clone();
            glib::idle_add_local_once(move || {
                ctrl_collapse.inner.borrow_mut().drop_in_flight = false;
                ctrl_collapse.collapse();
            });
            true
        });

        cancel_zone.add_controller(target);
    }

    fn wire_cancel_click_to_close(&self, cancel_zone: &GtkBox) {
        let click = GestureClick::new();
        click.set_button(0);
        let ctrl = self.clone();
        click.connect_pressed(move |_gesture, _n_press, _x, _y| {
            info!("[HỦY] Đóng lớp phủ (nhấp chuột vào Vùng hủy)");
            ctrl.collapse();
        });
        cancel_zone.add_controller(click);
    }

    fn wire_escape_key_to_close(&self, window: &ApplicationWindow) {
        let key_ctrl = EventControllerKey::new();
        let ctrl = self.clone();
        key_ctrl.connect_key_pressed(move |_controller, keyval, _keycode, _state| {
            if keyval == gdk::Key::Escape {
                info!("[HỦY] Đóng lớp phủ (phím Esc)");
                ctrl.collapse();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(key_ctrl);
    }

    fn wire_sensor_drop_motion(&self, motion: &DropControllerMotion) {
        let ctrl_enter = self.clone();
        motion.connect_enter(move |_motion, _x, _y| {
            cancel_timer(&mut ctrl_enter.inner.borrow_mut().collapse_timer);
        });

        let ctrl_leave = self.clone();
        motion.connect_leave(move |_motion| {
            ctrl_leave.schedule_collapse_check();
        });
    }

    fn wire_overlay_drop_motion(&self, motion: &DropControllerMotion) {
        let ctrl_enter = self.clone();
        motion.connect_enter(move |_motion, _x, _y| {
            let mut inner = ctrl_enter.inner.borrow_mut();
            inner.window_saw_drag = true;
            cancel_timer(&mut inner.collapse_timer);
        });

        let ctrl_leave = self.clone();
        motion.connect_leave(move |_motion| {
            ctrl_leave.schedule_collapse_check();
        });
    }
}

fn build_send_content_formats() -> gdk::ContentFormats {
    let mut builder = gdk::ContentFormatsBuilder::new()
        .add_type(gdk::FileList::static_type())
        .add_type(glib::Type::STRING);
    for &mime in drop_parser::SUPPORTED_MIME_TYPES {
        builder = builder.add_mime_type(mime);
    }
    builder.build()
}

fn build_cancel_content_formats() -> gdk::ContentFormats {
    let send_formats = build_send_content_formats();
    gdk::ContentFormatsBuilder::new()
        .add_formats(&send_formats)
        .add_mime_type("text/html")
        .add_mime_type("application/octet-stream")
        .add_mime_type("image/png")
        .add_mime_type("image/jpeg")
        .add_mime_type("UTF8_STRING")
        .build()
}

fn build_sensor_window(
    app: &Application,
    config: &Config,
) -> (ApplicationWindow, GtkBox, DropControllerMotion) {
    let sensor_window = ApplicationWindow::builder()
        .application(app)
        .title("PhoneDrop Sensor")
        .decorated(false)
        .build();
    sensor_window.add_css_class("phonedrop-sensor-window");

    sensor_window.init_layer_shell();
    sensor_window.set_namespace(Some("phonedrop-sensor"));
    sensor_window.set_layer(Layer::Overlay);
    sensor_window.set_exclusive_zone(-1);
    sensor_window.set_keyboard_mode(KeyboardMode::None);

    // Anchor only the single trigger edge so the compositor centers the strip automatically.
    match config.edge {
        EdgePosition::Bottom => sensor_window.set_anchor(Edge::Bottom, true),
        EdgePosition::Top => sensor_window.set_anchor(Edge::Top, true),
        EdgePosition::Left => sensor_window.set_anchor(Edge::Left, true),
        EdgePosition::Right => sensor_window.set_anchor(Edge::Right, true),
        EdgePosition::None => {}
    }

    let strip = GtkBox::builder()
        .orientation(Orientation::Horizontal)
        .hexpand(true)
        .vexpand(true)
        .build();
    strip.add_css_class("phonedrop-sensor-strip");

    let (strip_w, strip_h) =
        compute_sensor_size_from_display(config.edge, config.sensor_thickness_px, config.sensor_span_ratio);
    strip.set_size_request(strip_w, strip_h);
    sensor_window.set_default_size(strip_w, strip_h);
    sensor_window.set_child(Some(&strip));

    let motion = DropControllerMotion::new();
    sensor_window.add_controller(motion.clone());

    wire_sensor_monitor_sizing(&sensor_window, &strip, config);

    let logged_once = Rc::new(Cell::new(false));
    let edge = config.edge;
    sensor_window.connect_realize(move |win| {
        let Some(surface) = win.surface() else {
            return;
        };
        let logged = Rc::clone(&logged_once);
        surface.connect_layout(move |_surface, width, height| {
            if width > 0 && height > 0 && !logged.replace(true) {
                info!("Dải cảm biến mép sẵn sàng (edge={edge}, kích thước={width}x{height}px)");
            }
        });
    });

    (sensor_window, strip, motion)
}

fn wire_sensor_monitor_sizing(window: &ApplicationWindow, strip: &GtkBox, config: &Config) {
    let Some(display) = gdk::Display::default() else {
        return;
    };

    let edge = config.edge;
    let thickness = config.sensor_thickness_px;
    let span_ratio = config.sensor_span_ratio;
    let tracked_monitor: Rc<RefCell<Option<(gdk::Monitor, glib::SignalHandlerId)>>> =
        Rc::new(RefCell::new(None));

    let apply_size = {
        let win = window.clone();
        let strip = strip.clone();
        move |monitor: &gdk::Monitor| {
            let geom = monitor.geometry();
            let (w, h) = compute_sensor_size(
                edge,
                geom.width(),
                geom.height(),
                thickness,
                span_ratio,
            );
            strip.set_size_request(w, h);
            win.set_default_size(w, h);
            debug!("Cập nhật kích thước dải cảm biến ({edge}): {w}x{h}px");
        }
    };

    let bind_primary_monitor = {
        let tracked = Rc::clone(&tracked_monitor);
        let apply_size = apply_size.clone();
        move |monitors: &gtk4::gio::ListModel| {
            if let Some((old_mon, handler_id)) = tracked.borrow_mut().take() {
                old_mon.disconnect(handler_id);
            }
            if let Some(monitor) = monitors
                .item(0)
                .and_then(|obj| obj.downcast::<gdk::Monitor>().ok())
            {
                apply_size(&monitor);
                let apply_on_notify = apply_size.clone();
                let handler_id = monitor.connect_geometry_notify(move |mon| {
                    apply_on_notify(mon);
                });
                *tracked.borrow_mut() = Some((monitor, handler_id));
            }
        }
    };

    let monitors = display.monitors();
    bind_primary_monitor(&monitors);
    monitors.connect_items_changed(move |list, _pos, _removed, _added| {
        bind_primary_monitor(list);
    });
}

fn compute_sensor_size_from_display(
    edge: EdgePosition,
    thickness: i32,
    span_ratio: f64,
) -> (i32, i32) {
    let (mon_w, mon_h) = gdk::Display::default()
        .and_then(|d| d.monitors().item(0))
        .and_then(|obj| obj.downcast::<gdk::Monitor>().ok())
        .map(|m| {
            let g = m.geometry();
            (g.width(), g.height())
        })
        .filter(|&(w, h)| w > 0 && h > 0)
        .unwrap_or((FALLBACK_MONITOR_WIDTH, FALLBACK_MONITOR_HEIGHT));

    compute_sensor_size(edge, mon_w, mon_h, thickness, span_ratio)
}

fn compute_sensor_size(
    edge: EdgePosition,
    mon_w: i32,
    mon_h: i32,
    thickness: i32,
    span_ratio: f64,
) -> (i32, i32) {
    let safe_w = mon_w.max(MIN_SENSOR_SPAN_PX);
    let safe_h = mon_h.max(MIN_SENSOR_SPAN_PX);
    let t = thickness.max(1);

    match edge {
        EdgePosition::Bottom | EdgePosition::Top | EdgePosition::None => {
            let span = ((f64::from(safe_w) * span_ratio).round() as i32)
                .clamp(MIN_SENSOR_SPAN_PX, safe_w);
            (span, t)
        }
        EdgePosition::Left | EdgePosition::Right => {
            let span = ((f64::from(safe_h) * span_ratio).round() as i32)
                .clamp(MIN_SENSOR_SPAN_PX, safe_h);
            (t, span)
        }
    }
}

fn sync_send_hover_style(inner: &OverlayInner) {
    let active = matches!(inner.mode, OverlayMode::Expanded { .. })
        && (inner.sensor_pointer_inside || inner.send_zone_pointer_inside);
    if active {
        inner.send_card.add_css_class("drag-hover");
    } else {
        inner.send_card.remove_css_class("drag-hover");
    }
    inner.send_icon.queue_draw();
}

fn install_css() {
    let provider = CssProvider::new();
    provider.load_from_string(OVERLAY_CSS);
    if let Some(display) = gdk::Display::default() {
        gtk4::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk4::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn refresh_overlay_texts(inner: &OverlayInner) {
    let lang = inner.config.language;
    inner
        .cancel_title_label
        .set_label(i18n::overlay_cancel_title(lang));
    inner
        .cancel_subtitle_label
        .set_label(i18n::overlay_cancel_subtitle(lang));

    if !inner.device_status_received {
        inner
            .send_title_label
            .set_label(i18n::overlay_checking_devices(lang));
        inner
            .send_subtitle_label
            .set_label(i18n::overlay_send_subtitle(lang));
        inner.send_card.add_css_class("device-warning");
    } else if let Some(ref dev) = inner.selected_device {
        inner
            .send_title_label
            .set_label(&i18n::overlay_send_to(lang, &dev.name));
        inner
            .send_subtitle_label
            .set_label(i18n::overlay_send_subtitle(lang));
        inner.send_card.remove_css_class("device-warning");
    } else if !inner.daemon_available {
        inner
            .send_title_label
            .set_label(i18n::overlay_daemon_offline_title(lang));
        inner
            .send_subtitle_label
            .set_label(i18n::overlay_daemon_offline_subtitle(lang));
        inner.send_card.add_css_class("device-warning");
    } else {
        inner
            .send_title_label
            .set_label(i18n::overlay_no_device_title(lang));
        inner
            .send_subtitle_label
            .set_label(i18n::overlay_no_device_subtitle(lang));
        inner.send_card.add_css_class("device-warning");
    }
}

fn build_send_zone(lang: Language) -> (GtkBox, GtkBox, DrawingArea, Label, Label) {
    let outer = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();
    outer.add_css_class("phonedrop-zone-outer");

    let card = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .halign(Align::Fill)
        .valign(Align::Fill)
        .build();
    card.add_css_class("phonedrop-card");
    card.add_css_class("phonedrop-send-card");
    card.add_css_class("device-warning");

    let content = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(8)
        .halign(Align::Center)
        .valign(Align::Center)
        .hexpand(true)
        .vexpand(true)
        .build();

    let icon = DrawingArea::builder()
        .content_width(112)
        .content_height(78)
        .halign(Align::Center)
        .build();

    let title = Label::builder()
        .label(i18n::overlay_checking_devices(lang))
        .halign(Align::Center)
        .build();
    title.add_css_class("phonedrop-send-title");

    let subtitle = Label::builder()
        .label(i18n::overlay_send_subtitle(lang))
        .halign(Align::Center)
        .build();
    subtitle.add_css_class("phonedrop-send-subtitle");

    content.append(&icon);
    content.append(&title);
    content.append(&subtitle);
    card.append(&content);
    outer.append(&card);

    (outer, card, icon, title, subtitle)
}

fn build_cancel_zone(lang: Language) -> (GtkBox, GtkBox, Label, Label) {
    let outer = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .build();
    outer.add_css_class("phonedrop-zone-outer");

    let card = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .halign(Align::Fill)
        .valign(Align::Fill)
        .build();
    card.add_css_class("phonedrop-card");
    card.add_css_class("phonedrop-cancel-card");

    let content = GtkBox::builder()
        .orientation(Orientation::Vertical)
        .spacing(8)
        .halign(Align::Center)
        .valign(Align::Center)
        .hexpand(true)
        .vexpand(true)
        .build();

    let label = Label::builder()
        .label(i18n::overlay_cancel_title(lang))
        .halign(Align::Center)
        .build();
    label.add_css_class("phonedrop-cancel-label");

    let subtitle = Label::builder()
        .label(i18n::overlay_cancel_subtitle(lang))
        .halign(Align::Center)
        .build();
    subtitle.add_css_class("phonedrop-cancel-subtitle");

    content.append(&label);
    content.append(&subtitle);
    card.append(&content);
    outer.append(&card);

    (outer, card, label, subtitle)
}

fn attach_zones(grid: &Grid, edge: EdgePosition, send_zone: &GtkBox, cancel_zone: &GtkBox) {
    match edge {
        EdgePosition::Bottom | EdgePosition::None => {
            grid.set_row_homogeneous(true);
            grid.attach(cancel_zone, 0, 0, 1, 3);
            grid.attach(send_zone, 0, 3, 1, 1);
        }
        EdgePosition::Top => {
            grid.set_row_homogeneous(true);
            grid.attach(send_zone, 0, 0, 1, 1);
            grid.attach(cancel_zone, 0, 1, 1, 3);
        }
        EdgePosition::Left => {
            grid.set_column_homogeneous(true);
            grid.attach(send_zone, 0, 0, 1, 1);
            grid.attach(cancel_zone, 1, 0, 3, 1);
        }
        EdgePosition::Right => {
            grid.set_column_homogeneous(true);
            grid.attach(cancel_zone, 0, 0, 3, 1);
            grid.attach(send_zone, 3, 0, 1, 1);
        }
    }
}

fn negotiate_action(drop: &gdk::Drop) -> gdk::DragAction {
    let actions = drop.actions();
    if actions.contains(gdk::DragAction::COPY) {
        gdk::DragAction::COPY
    } else if actions.contains(gdk::DragAction::LINK) {
        gdk::DragAction::LINK
    } else {
        gdk::DragAction::empty()
    }
}

fn cancel_timer(slot: &mut Option<glib::SourceId>) {
    if let Some(source_id) = slot.take() {
        source_id.remove();
    }
}

fn draw_send_wireframe_icon(cr: &cairo::Context, width: f64, height: f64, hovered: bool) {
    let (r, g, b) = if hovered {
        (0.49, 0.83, 0.99) // #7dd3fc
    } else {
        (0.95, 0.96, 0.98) // #f1f5f9
    };
    cr.set_source_rgba(r, g, b, 0.95);
    cr.set_line_width(2.5);
    cr.set_line_join(cairo::LineJoin::Round);
    cr.set_line_cap(cairo::LineCap::Round);

    // Outer target rectangle matching docs/overlay-wireframe.png
    let box_w = width * 0.72;
    let box_h = height * 0.56;
    let box_x = (width - box_w) / 2.0;
    let box_y = height * 0.08;
    cr.rectangle(box_x, box_y, box_w, box_h);
    let _ = cr.stroke();

    // Upward arrow entering from below into the rectangle
    let cx = width / 2.0;
    let arrow_top = box_y + box_h * 0.42;
    let arrow_bottom = height * 0.94;
    let wing_x = box_w * 0.22;
    let wing_y = arrow_top + box_h * 0.34;

    cr.move_to(cx, arrow_bottom);
    cr.line_to(cx, arrow_top);
    cr.move_to(cx - wing_x, wing_y);
    cr.line_to(cx, arrow_top);
    cr.line_to(cx + wing_x, wing_y);
    let _ = cr.stroke();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sensor_size_matches_edge_orientation() {
        assert_eq!(compute_sensor_size(EdgePosition::Bottom, 1920, 1080, 3, 0.30), (576, 3));
        assert_eq!(compute_sensor_size(EdgePosition::Top, 1920, 1080, 3, 0.30), (576, 3));
        assert_eq!(compute_sensor_size(EdgePosition::Left, 1920, 1080, 3, 0.30), (3, 324));
        assert_eq!(compute_sensor_size(EdgePosition::Right, 1920, 1080, 3, 0.30), (3, 324));
    }
}
