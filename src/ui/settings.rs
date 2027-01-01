use std::path::PathBuf;
use std::sync::Arc;

use gtk4::gdk;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::{
    Align, Application, ApplicationWindow, Box as GtkBox, Button, DropDown, EventControllerKey,
    Label, Orientation, Scale, SpinButton, StringList,
};
use tokio::sync::mpsc::UnboundedSender;
use tracing::{error, info};

use crate::config::{
    self, EdgePosition, PersistedSettings, MAX_EDGE_DELAY_MS, MAX_OVERLAY_OPACITY,
    MIN_OVERLAY_OPACITY,
};
use crate::i18n::{self, Language, SharedLanguage};
use crate::ui::overlay::OverlayController;

const EDGE_POSITIONS: [EdgePosition; 5] = [
    EdgePosition::Bottom,
    EdgePosition::Top,
    EdgePosition::Left,
    EdgePosition::Right,
    EdgePosition::None,
];

const LANGUAGE_CHOICES: [(Language, &str); 2] = [
    (Language::Vi, "Tiếng Việt"),
    (Language::En, "English"),
];

#[derive(Clone)]
pub struct SettingsWindow {
    window: ApplicationWindow,
    edge_label: Label,
    edge_dropdown: DropDown,
    delay_label: Label,
    delay_spin: SpinButton,
    opacity_label: Label,
    opacity_scale: Scale,
    opacity_value_label: Label,
    language_label: Label,
    language_dropdown: DropDown,
    hint_label: Label,
    feedback_label: Label,
    close_btn: Button,
    save_btn: Button,
    overlay: OverlayController,
}

impl SettingsWindow {
    pub fn build(
        app: &Application,
        overlay: OverlayController,
        config_path: PathBuf,
        shared_language: Arc<SharedLanguage>,
        tray_refresh_tx: UnboundedSender<()>,
    ) -> Self {
        let initial_lang = shared_language.get();

        let window = ApplicationWindow::builder()
            .application(app)
            .title(i18n::settings_window_title(initial_lang))
            .default_width(420)
            .default_height(290)
            .resizable(false)
            .hide_on_close(true)
            .build();

        let root = GtkBox::builder()
            .orientation(Orientation::Vertical)
            .spacing(12)
            .margin_top(18)
            .margin_bottom(18)
            .margin_start(20)
            .margin_end(20)
            .build();

        // Row 1: Edge position selector
        let edge_row = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .spacing(12)
            .build();
        let edge_label = Label::builder()
            .label(i18n::settings_edge_label(initial_lang))
            .halign(Align::Start)
            .hexpand(true)
            .build();
        let edge_dropdown = DropDown::new(
            Some(edge_string_list(initial_lang)),
            gtk4::Expression::NONE,
        );
        edge_dropdown.set_hexpand(false);
        edge_row.append(&edge_label);
        edge_row.append(&edge_dropdown);

        // Row 2: Dwell delay spin button
        let delay_row = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .spacing(12)
            .build();
        let delay_label = Label::builder()
            .label(i18n::settings_delay_label(initial_lang))
            .halign(Align::Start)
            .hexpand(true)
            .build();
        let delay_spin = SpinButton::with_range(0.0, MAX_EDGE_DELAY_MS as f64, 10.0);
        delay_spin.set_digits(0);
        delay_spin.set_numeric(true);
        delay_spin.set_increments(10.0, 50.0);
        delay_row.append(&delay_label);
        delay_row.append(&delay_spin);

        // Row 3: Overlay opacity slider
        let opacity_row = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .spacing(12)
            .build();
        let opacity_label = Label::builder()
            .label(i18n::settings_opacity_label(initial_lang))
            .halign(Align::Start)
            .build();
        let opacity_scale =
            Scale::with_range(Orientation::Horizontal, MIN_OVERLAY_OPACITY, MAX_OVERLAY_OPACITY, 0.05);
        opacity_scale.set_draw_value(false);
        opacity_scale.set_hexpand(true);
        opacity_scale.set_width_request(150);
        let opacity_value_label = Label::builder()
            .label("100%")
            .width_chars(4)
            .xalign(1.0)
            .build();
        opacity_row.append(&opacity_label);
        opacity_row.append(&opacity_scale);
        opacity_row.append(&opacity_value_label);

        let opacity_val_clone = opacity_value_label.clone();
        opacity_scale.connect_value_changed(move |scale| {
            let pct = (scale.value() * 100.0).round() as i32;
            opacity_val_clone.set_label(&format!("{pct}%"));
        });

        // Row 4: Language selector
        let language_row = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .spacing(12)
            .build();
        let language_label = Label::builder()
            .label(i18n::settings_language_label(initial_lang))
            .halign(Align::Start)
            .hexpand(true)
            .build();
        let lang_labels: Vec<&str> = LANGUAGE_CHOICES.iter().map(|(_, label)| *label).collect();
        let language_dropdown =
            DropDown::new(Some(StringList::new(&lang_labels)), gtk4::Expression::NONE);
        language_dropdown.set_hexpand(false);
        language_row.append(&language_label);
        language_row.append(&language_dropdown);

        let hint_label = Label::builder()
            .label(i18n::settings_hint(initial_lang))
            .wrap(true)
            .xalign(0.0)
            .build();
        hint_label.add_css_class("dim-label");

        let feedback_label = Label::builder()
            .label("")
            .wrap(true)
            .xalign(0.0)
            .visible(false)
            .build();

        // Action buttons
        let actions = GtkBox::builder()
            .orientation(Orientation::Horizontal)
            .spacing(8)
            .halign(Align::End)
            .margin_top(6)
            .build();
        let close_btn = Button::with_label(i18n::settings_close_btn(initial_lang));
        let save_btn = Button::with_label(i18n::settings_save_btn(initial_lang));
        save_btn.add_css_class("suggested-action");
        actions.append(&close_btn);
        actions.append(&save_btn);

        root.append(&edge_row);
        root.append(&delay_row);
        root.append(&opacity_row);
        root.append(&language_row);
        root.append(&hint_label);
        root.append(&feedback_label);
        root.append(&actions);
        window.set_child(Some(&root));

        window.set_visible(false);

        let settings_win = Self {
            window: window.clone(),
            edge_label,
            edge_dropdown,
            delay_label,
            delay_spin,
            opacity_label,
            opacity_scale,
            opacity_value_label,
            language_label,
            language_dropdown,
            hint_label,
            feedback_label,
            close_btn: close_btn.clone(),
            save_btn: save_btn.clone(),
            overlay,
        };

        // Close button
        let win_close = window.clone();
        close_btn.connect_clicked(move |_| {
            win_close.set_visible(false);
        });

        // Escape key closes the settings window
        let key_ctrl = EventControllerKey::new();
        let win_esc = window.clone();
        key_ctrl.connect_key_pressed(move |_ctrl, keyval, _keycode, _state| {
            if keyval == gdk::Key::Escape {
                win_esc.set_visible(false);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        });
        window.add_controller(key_ctrl);

        // Save & Apply button
        let sw_save = settings_win.clone();
        save_btn.connect_clicked(move |_| {
            let edge_idx = sw_save.edge_dropdown.selected() as usize;
            let edge = EDGE_POSITIONS
                .get(edge_idx)
                .copied()
                .unwrap_or(EdgePosition::Bottom);
            let edge_delay_ms = sw_save
                .delay_spin
                .value()
                .round()
                .clamp(0.0, MAX_EDGE_DELAY_MS as f64) as u64;
            let overlay_opacity = config::clamp_opacity(sw_save.opacity_scale.value());
            let lang_idx = sw_save.language_dropdown.selected() as usize;
            let language = LANGUAGE_CHOICES
                .get(lang_idx)
                .map(|(l, _)| *l)
                .unwrap_or(Language::Vi);

            let new_settings = PersistedSettings {
                edge,
                edge_delay_ms,
                overlay_opacity,
                language,
            };

            match config::save_persisted(&config_path, new_settings) {
                Ok(()) => {
                    info!(
                        "Đã lưu cấu hình tại {}: edge={}, edge_delay_ms={}, opacity={:.2}, lang={}",
                        config_path.display(),
                        edge,
                        edge_delay_ms,
                        overlay_opacity,
                        language
                    );
                    shared_language.set(language);
                    let _ = tray_refresh_tx.send(());
                    sw_save.feedback_label.set_visible(false);
                    sw_save.overlay.apply_settings(new_settings);
                    sw_save.apply_language(language);
                    sw_save.window.set_visible(false);
                }
                Err(err) => {
                    error!("{err}");
                    sw_save.feedback_label.set_label(&err);
                    sw_save.feedback_label.set_visible(true);
                }
            }
        });

        settings_win
    }

    pub fn show(&self) {
        let current = self.overlay.current_settings();
        self.apply_language(current.language);

        let edge_idx = EDGE_POSITIONS
            .iter()
            .position(|pos| *pos == current.edge)
            .unwrap_or(0) as u32;
        self.edge_dropdown.set_selected(edge_idx);
        self.delay_spin.set_value(current.edge_delay_ms as f64);
        self.opacity_scale.set_value(current.overlay_opacity);
        let pct = (current.overlay_opacity * 100.0).round() as i32;
        self.opacity_value_label.set_label(&format!("{pct}%"));

        let lang_idx = LANGUAGE_CHOICES
            .iter()
            .position(|(l, _)| *l == current.language)
            .unwrap_or(0) as u32;
        self.language_dropdown.set_selected(lang_idx);
        self.feedback_label.set_visible(false);
        self.window.present();
    }

    fn apply_language(&self, lang: Language) {
        let prev_edge_idx = self.edge_dropdown.selected();
        self.window.set_title(Some(i18n::settings_window_title(lang)));
        self.edge_label.set_label(i18n::settings_edge_label(lang));
        self.edge_dropdown.set_model(Some(&edge_string_list(lang)));
        self.edge_dropdown.set_selected(prev_edge_idx);
        self.delay_label.set_label(i18n::settings_delay_label(lang));
        self.opacity_label
            .set_label(i18n::settings_opacity_label(lang));
        self.language_label
            .set_label(i18n::settings_language_label(lang));
        self.hint_label.set_label(i18n::settings_hint(lang));
        self.close_btn.set_label(i18n::settings_close_btn(lang));
        self.save_btn.set_label(i18n::settings_save_btn(lang));
    }

    pub fn close_window(&self) {
        self.window.set_hide_on_close(false);
        self.window.close();
    }
}

fn edge_string_list(lang: Language) -> StringList {
    let labels: Vec<&str> = EDGE_POSITIONS
        .iter()
        .map(|edge| i18n::edge_label(lang, *edge))
        .collect();
    StringList::new(&labels)
}
