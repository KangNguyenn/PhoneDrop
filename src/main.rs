mod config;
mod i18n;
mod ipc;
mod kdeconnect;
mod notify;
mod tray;
mod ui;

use std::cell::RefCell;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::Arc;
use std::thread;

use clap::{Parser, Subcommand};
use gtk4::gio::ApplicationFlags;
use gtk4::glib;
use gtk4::prelude::*;
use gtk4::Application;
use tokio::sync::watch;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

use crate::config::{Config, EdgePosition};
use crate::i18n::{Language, SharedLanguage};
use crate::ipc::{DaemonStatusState, IpcRequest, UiCommand};
use crate::kdeconnect::dbus::DbusKdeConnectBackend;
use crate::kdeconnect::BackendCommand;
use crate::notify::Notifier;
use crate::tray::DeviceSelectionState;
use crate::ui::overlay::OverlayController;
use crate::ui::settings::SettingsWindow;

#[derive(Debug, Parser)]
#[command(
    name = "phonedrop",
    version,
    about = "Gửi nhanh file và liên kết sang điện thoại qua kéo-thả & KDE Connect"
)]
struct Cli {
    /// Cạnh màn hình đặt dải cảm biến (ưu tiên hơn file cấu hình; mặc định: bottom)
    #[arg(long, env = "PHONEDROP_EDGE", global = true)]
    edge: Option<EdgePosition>,

    /// Độ trễ giữ con trỏ tại dải cảm biến trước khi bung lớp phủ (ms; mặc định: 150)
    #[arg(long, env = "PHONEDROP_EDGE_DELAY_MS", global = true)]
    edge_delay_ms: Option<u64>,

    /// Độ mờ tổng thể của lớp phủ (0.2..=1.0; mặc định: 1.0)
    #[arg(long, env = "PHONEDROP_OPACITY", global = true)]
    opacity: Option<f64>,

    /// Ngôn ngữ giao diện (vi | en; mặc định: vi)
    #[arg(long, env = "PHONEDROP_LANG", global = true)]
    lang: Option<Language>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Chạy tiến trình daemon PhoneDrop (mặc định khi không truyền subcommand)
    Daemon,
    /// Mở lớp phủ toàn màn hình qua IPC
    Show,
    /// Thu gọn lớp phủ về dải cảm biến qua IPC
    Hide,
    /// Bật/tắt lớp phủ qua IPC
    Toggle,
    /// Mở cửa sổ cài đặt tối giản (chỉnh mép & độ trễ)
    Settings,
    /// Kiểm tra trạng thái daemon đang chạy
    Status,
    /// Khởi động daemon qua systemd user (`systemctl --user start phonedrop.service`)
    Start,
    /// Dừng daemon qua systemd user (`systemctl --user stop phonedrop.service`)
    Stop,
    /// Bật tự khởi động daemon cùng phiên qua systemd user (`systemctl --user enable phonedrop.service`)
    Enable,
    /// Tắt tự khởi động daemon cùng phiên qua systemd user (`systemctl --user disable phonedrop.service`)
    Disable,
}

const SYSTEMD_UNIT: &str = "phonedrop.service";
/// `systemctl` exit code for "unit not found / not installed" (LSB: program is not installed).
const SYSTEMCTL_UNIT_NOT_FOUND: i32 = 5;

fn main() -> ExitCode {
    let cli = Cli::parse();

    // Fast-path lifecycle commands delegate to systemd user before touching GTK4 or Tokio.
    match cli.command {
        Some(Command::Start) => return run_systemctl("start"),
        Some(Command::Stop) => return run_systemctl("stop"),
        Some(Command::Enable) => return run_systemctl("enable"),
        Some(Command::Disable) => return run_systemctl("disable"),
        _ => {}
    }

    let config = Config::load(cli.edge, cli.edge_delay_ms, cli.opacity, cli.lang);

    // Fast-path IPC commands run before initializing GTK4 or Tokio.
    if let Some(ipc_req) = cli.command.as_ref().and_then(command_to_ipc) {
        return match ipc::send_command(&config.socket_path, ipc_req) {
            Ok(reply) => {
                println!("{reply}");
                ExitCode::SUCCESS
            }
            Err(err) => {
                eprintln!("{err}");
                ExitCode::FAILURE
            }
        };
    }

    init_tracing();

    if let Err(err) = ipc::prepare_socket_path(&config.socket_path) {
        error!("{err}");
        return ExitCode::FAILURE;
    }

    let (ui_tx, ui_rx) = async_channel::bounded::<UiCommand>(64);
    let (backend_tx, backend_rx) = tokio::sync::mpsc::unbounded_channel::<BackendCommand>();
    let (tray_refresh_tx, tray_refresh_rx) = tokio::sync::mpsc::unbounded_channel::<()>();
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let status = Arc::new(DaemonStatusState::new(config.edge, config.edge_delay_ms));
    let shared_language = Arc::new(SharedLanguage::new(config.language));

    let bg_socket = config.socket_path.clone();
    let bg_status = Arc::clone(&status);
    let bg_language = Arc::clone(&shared_language);
    let bg_shutdown_tx = shutdown_tx.clone();
    let bg_ui_tx = ui_tx;
    let bg_tray_refresh_tx = tray_refresh_tx.clone();

    let tokio_thread = thread::Builder::new()
        .name("phonedrop-tokio".to_owned())
        .spawn(move || {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(rt) => rt,
                Err(err) => {
                    error!("Không khởi tạo được Tokio runtime: {err}");
                    let _ = bg_ui_tx.send_blocking(UiCommand::Quit);
                    return;
                }
            };

            runtime.block_on(async move {
                let signal_tx = bg_ui_tx.clone();
                let signal_shutdown_tx = bg_shutdown_tx.clone();
                let mut signal_shutdown_rx = shutdown_rx.clone();

                let signal_task = tokio::spawn(async move {
                    wait_for_termination_signal(&mut signal_shutdown_rx).await;
                    let _ = signal_shutdown_tx.send(true);
                    let _ = signal_tx.send(UiCommand::Quit).await;
                });

                let backend = Arc::new(DbusKdeConnectBackend::new());
                let selection = Arc::new(DeviceSelectionState::new());
                let notifier = Arc::new(Notifier::new(Arc::clone(&bg_language)));

                let transfer_task = tokio::spawn(crate::kdeconnect::dbus::run_backend_command_loop(
                    backend_rx,
                    Arc::clone(&backend) as Arc<dyn crate::kdeconnect::TransferBackend>,
                    Arc::clone(&selection),
                    notifier,
                    Arc::clone(&bg_language),
                    shutdown_rx.clone(),
                ));

                let tray_task = tokio::spawn(tray::run_tray_and_device_watcher(
                    tray::TrayWatcherParams {
                        backend,
                        selection,
                        status: Arc::clone(&bg_status),
                        shared_language: bg_language,
                        ui_tx: bg_ui_tx.clone(),
                        refresh_tx: bg_tray_refresh_tx,
                        refresh_rx: tray_refresh_rx,
                        shutdown_rx: shutdown_rx.clone(),
                    },
                ));

                ipc::run_server(
                    &bg_socket,
                    bg_ui_tx,
                    bg_status,
                    shutdown_rx,
                )
                .await;
                let _ = tray_task.await;
                let _ = transfer_task.await;
                let _ = signal_task.await;
            });
        })
        .expect("spawn phonedrop-tokio thread");

    let app = Application::builder()
        .application_id("dev.phonedrop.prototype")
        .flags(ApplicationFlags::NON_UNIQUE)
        .build();

    let socket_for_quit = config.socket_path.clone();
    let config_for_ui = config.clone();
    let status_for_ui = Arc::clone(&status);
    let language_for_ui = Arc::clone(&shared_language);
    let shutdown_tx_for_ui = shutdown_tx.clone();
    let rx_slot = Rc::new(RefCell::new(Some(ui_rx)));
    let backend_tx_slot = Rc::new(RefCell::new(Some(backend_tx)));
    let tray_refresh_tx_slot = Rc::new(RefCell::new(Some(tray_refresh_tx)));
    let initialized = Rc::new(RefCell::new(false));

    app.connect_activate(move |app| {
        if *initialized.borrow() {
            return;
        }
        *initialized.borrow_mut() = true;

        let Some(backend_tx) = backend_tx_slot.borrow_mut().take() else {
            return;
        };
        let Some(tray_refresh_tx) = tray_refresh_tx_slot.borrow_mut().take() else {
            return;
        };

        let hold_guard = Rc::new(RefCell::new(Some(app.hold())));
        let overlay = OverlayController::build(
            app,
            config_for_ui.clone(),
            Arc::clone(&status_for_ui),
            backend_tx,
        );
        let settings_win = SettingsWindow::build(
            app,
            overlay.clone(),
            config_for_ui.config_path.clone(),
            Arc::clone(&language_for_ui),
            tray_refresh_tx,
        );

        info!(
            "PhoneDrop đã sẵn sàng (edge={}, delay={}ms, opacity={:.2}, lang={}, config={}, socket={})",
            config_for_ui.edge,
            config_for_ui.edge_delay_ms,
            config_for_ui.overlay_opacity,
            config_for_ui.language,
            config_for_ui.config_path.display(),
            socket_for_quit.display()
        );

        let Some(ui_rx) = rx_slot.borrow_mut().take() else {
            return;
        };

        let app_clone = app.clone();
        let hold_clone = Rc::clone(&hold_guard);
        let overlay_clone = overlay.clone();
        let settings_clone = settings_win.clone();
        let shutdown_tx_clone = shutdown_tx_for_ui.clone();
        let socket_clone = socket_for_quit.clone();

        glib::spawn_future_local(async move {
            while let Ok(cmd) = ui_rx.recv().await {
                match cmd {
                    UiCommand::Show => overlay_clone.show(true),
                    UiCommand::Hide => overlay_clone.hide(),
                    UiCommand::Toggle => overlay_clone.toggle(),
                    UiCommand::OpenSettings => settings_clone.show(),
                    UiCommand::UpdateDeviceStatus {
                        daemon_available,
                        selected_device,
                    } => {
                        overlay_clone.update_device_status(daemon_available, selected_device);
                    }
                    UiCommand::Quit => {
                        info!("Nhận lệnh Quit — đang thoát gọn gàng");
                        let _ = shutdown_tx_clone.send(true);
                        ipc::remove_socket_file(&socket_clone);
                        settings_clone.close_window();
                        overlay_clone.close_window();
                        let _ = hold_clone.borrow_mut().take();
                        app_clone.quit();
                        break;
                    }
                }
            }
        });
    });

    // Pass empty argv so GLib does not reject clap's CLI options.
    let exit_code = app.run_with_args(&[] as &[&str]);

    let _ = shutdown_tx.send(true);
    let _ = tokio_thread.join();
    ipc::remove_socket_file(&config.socket_path);

    if exit_code == glib::ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn command_to_ipc(cmd: &Command) -> Option<IpcRequest> {
    match cmd {
        Command::Daemon => None,
        Command::Show => Some(IpcRequest::Show),
        Command::Hide => Some(IpcRequest::Hide),
        Command::Toggle => Some(IpcRequest::Toggle),
        Command::Settings => Some(IpcRequest::Settings),
        Command::Status => Some(IpcRequest::Status),
        Command::Start | Command::Stop | Command::Enable | Command::Disable => None,
    }
}

/// Runs `systemctl --user <action> phonedrop.service`, inheriting stdout/stderr and
/// propagating its exit code.
fn run_systemctl(action: &str) -> ExitCode {
    let status = match std::process::Command::new("systemctl")
        .args(["--user", action, SYSTEMD_UNIT])
        .status()
    {
        Ok(status) => status,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            eprintln!(
                "Không tìm thấy lệnh `systemctl`. `phonedrop {action}` cần systemd user; \
                 hãy chạy daemon trực tiếp bằng `phonedrop`."
            );
            return ExitCode::FAILURE;
        }
        Err(err) => {
            eprintln!("Không chạy được `systemctl --user {action} {SYSTEMD_UNIT}`: {err}");
            return ExitCode::FAILURE;
        }
    };

    match status.code() {
        Some(0) => ExitCode::SUCCESS,
        Some(code) => {
            if code == SYSTEMCTL_UNIT_NOT_FOUND {
                eprintln!(
                    "Service {SYSTEMD_UNIT} chưa được cài. Hãy chạy `./install.sh` để cài \
                     systemd user service."
                );
            }
            ExitCode::from(u8::try_from(code).unwrap_or(1))
        }
        None => {
            eprintln!("`systemctl` bị dừng bởi tín hiệu.");
            ExitCode::FAILURE
        }
    }
}

fn init_tracing() {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(false)
        .init();
}

async fn wait_for_termination_signal(shutdown_rx: &mut watch::Receiver<bool>) {
    let mut sigterm =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).ok();

    tokio::select! {
        _ = tokio::signal::ctrl_c() => {
            info!("Nhận tín hiệu SIGINT");
        }
        _ = async {
            if let Some(ref mut stream) = sigterm {
                stream.recv().await;
            } else {
                std::future::pending::<()>().await;
            }
        } => {
            info!("Nhận tín hiệu SIGTERM");
        }
        _ = shutdown_rx.changed() => {}
    }
}
