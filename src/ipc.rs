use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream as StdUnixStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use async_channel::Sender;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader as TokioBufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::sync::watch;
use tracing::{debug, error, info, warn};

use crate::config::EdgePosition;
use crate::kdeconnect::DeviceInfo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UiCommand {
    Show,
    Hide,
    Toggle,
    OpenSettings,
    UpdateDeviceStatus {
        daemon_available: bool,
        selected_device: Option<DeviceInfo>,
    },
    Quit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcRequest {
    Show,
    Hide,
    Toggle,
    Settings,
    Status,
    Quit,
}

impl IpcRequest {
    pub fn as_wire_line(self) -> &'static str {
        match self {
            IpcRequest::Show => "SHOW\n",
            IpcRequest::Hide => "HIDE\n",
            IpcRequest::Toggle => "TOGGLE\n",
            IpcRequest::Settings => "SETTINGS\n",
            IpcRequest::Status => "STATUS\n",
            IpcRequest::Quit => "QUIT\n",
        }
    }

    fn parse(line: &str) -> Option<Self> {
        match line.trim().to_ascii_uppercase().as_str() {
            "SHOW" => Some(IpcRequest::Show),
            "HIDE" => Some(IpcRequest::Hide),
            "TOGGLE" => Some(IpcRequest::Toggle),
            "SETTINGS" => Some(IpcRequest::Settings),
            "STATUS" => Some(IpcRequest::Status),
            "QUIT" => Some(IpcRequest::Quit),
            _ => None,
        }
    }
}

pub struct DaemonStatusState {
    expanded: AtomicBool,
    layer_shell_active: AtomicBool,
    edge: AtomicU8,
    edge_delay_ms: AtomicU64,
    selected_device_name: RwLock<Option<String>>,
}

impl DaemonStatusState {
    pub fn new(edge: EdgePosition, edge_delay_ms: u64) -> Self {
        Self {
            expanded: AtomicBool::new(false),
            layer_shell_active: AtomicBool::new(false),
            edge: AtomicU8::new(edge.to_u8()),
            edge_delay_ms: AtomicU64::new(edge_delay_ms),
            selected_device_name: RwLock::new(None),
        }
    }

    pub fn set_expanded(&self, expanded: bool) {
        self.expanded.store(expanded, Ordering::Release);
    }

    pub fn set_layer_shell_active(&self, active: bool) {
        self.layer_shell_active.store(active, Ordering::Release);
    }

    pub fn update_settings(&self, edge: EdgePosition, edge_delay_ms: u64) {
        self.edge.store(edge.to_u8(), Ordering::Release);
        self.edge_delay_ms.store(edge_delay_ms, Ordering::Release);
    }

    pub fn set_selected_device(&self, name: Option<String>) {
        *self.selected_device_name.write().expect("status lock") = name;
    }

    pub fn format_status_line(&self) -> String {
        let edge = EdgePosition::from_u8(self.edge.load(Ordering::Acquire));
        let delay_ms = self.edge_delay_ms.load(Ordering::Acquire);
        let device = self
            .selected_device_name
            .read()
            .expect("status lock")
            .clone()
            .unwrap_or_else(|| "none".to_owned());
        format!(
            "OK running expanded={} layer_shell={} edge={} delay_ms={} device={}\n",
            self.expanded.load(Ordering::Acquire),
            self.layer_shell_active.load(Ordering::Acquire),
            edge,
            delay_ms,
            device,
        )
    }
}

/// Fast-path synchronous IPC client executed before initializing GTK4 or Tokio.
pub fn send_command(socket_path: &Path, request: IpcRequest) -> Result<String, String> {
    let mut stream = StdUnixStream::connect(socket_path).map_err(|err| {
        format!(
            "Không thể kết nối tới daemon PhoneDrop tại {}: {err}. Hãy đảm bảo daemon đang chạy (`phonedrop`).",
            socket_path.display()
        )
    })?;

    let timeout = Duration::from_secs(2);
    let _ = stream.set_read_timeout(Some(timeout));
    let _ = stream.set_write_timeout(Some(timeout));

    stream
        .write_all(request.as_wire_line().as_bytes())
        .map_err(|err| format!("Lỗi gửi lệnh IPC: {err}"))?;
    stream
        .flush()
        .map_err(|err| format!("Lỗi flush lệnh IPC: {err}"))?;

    let mut reader = BufReader::new(stream);
    let mut response = String::new();
    reader
        .read_line(&mut response)
        .map_err(|err| format!("Lỗi đọc phản hồi IPC: {err}"))?;

    Ok(response.trim_end().to_owned())
}

/// Ensures no other PhoneDrop daemon owns `socket_path` and removes stale socket files.
pub fn prepare_socket_path(socket_path: &Path) -> Result<(), String> {
    if socket_path.exists() {
        if StdUnixStream::connect(socket_path).is_ok() {
            return Err(format!(
                "Daemon PhoneDrop đang chạy (socket {} đang hoạt động).",
                socket_path.display()
            ));
        }

        std::fs::remove_file(socket_path).map_err(|err| {
            format!(
                "Không thể xóa stale socket {}: {err}",
                socket_path.display()
            )
        })?;
    }

    if let Some(parent) = socket_path.parent() {
        if !parent.exists() {
            std::fs::create_dir_all(parent).map_err(|err| {
                format!(
                    "Không thể tạo thư mục chứa socket {}: {err}",
                    parent.display()
                )
            })?;
        }
    }

    Ok(())
}

pub fn remove_socket_file(socket_path: &Path) {
    match std::fs::remove_file(socket_path) {
        Ok(()) => debug!("Đã xóa socket IPC {}", socket_path.display()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => warn!("Không thể xóa socket IPC {}: {err}", socket_path.display()),
    }
}

pub async fn run_server(
    socket_path: &Path,
    ui_tx: Sender<UiCommand>,
    status: Arc<DaemonStatusState>,
    shutdown_tx: watch::Sender<bool>,
    mut shutdown_rx: watch::Receiver<bool>,
) {
    let listener = match UnixListener::bind(socket_path) {
        Ok(listener) => listener,
        Err(err) => {
            error!("Không thể bind Unix socket {}: {err}", socket_path.display());
            let _ = ui_tx.send(UiCommand::Quit).await;
            return;
        }
    };

    info!("IPC server lắng nghe tại {}", socket_path.display());

    loop {
        tokio::select! {
            accept_res = listener.accept() => {
                match accept_res {
                    Ok((stream, _addr)) => {
                        let tx = ui_tx.clone();
                        let st = Arc::clone(&status);
                        let sh_tx = shutdown_tx.clone();
                        tokio::spawn(async move {
                            handle_connection(stream, tx, st, sh_tx).await;
                        });
                    }
                    Err(err) => {
                        warn!("Lỗi accept kết nối IPC: {err}");
                    }
                }
            }
            changed = shutdown_rx.changed() => {
                if changed.is_err() || *shutdown_rx.borrow() {
                    info!("Đang dừng IPC server...");
                    break;
                }
            }
        }
    }

    drop(listener);
    remove_socket_file(socket_path);
}

async fn handle_connection(
    stream: UnixStream,
    ui_tx: Sender<UiCommand>,
    status: Arc<DaemonStatusState>,
    shutdown_tx: watch::Sender<bool>,
) {
    let (read_half, mut write_half) = stream.into_split();
    let mut reader = TokioBufReader::new(read_half);
    let mut line = String::new();

    if let Err(err) = reader.read_line(&mut line).await {
        debug!("Lỗi đọc dữ liệu từ client IPC: {err}");
        return;
    }

    let response = match IpcRequest::parse(&line) {
        Some(IpcRequest::Show) => {
            if ui_tx.send(UiCommand::Show).await.is_ok() {
                "OK shown\n".to_owned()
            } else {
                "ERR UI closed\n".to_owned()
            }
        }
        Some(IpcRequest::Hide) => {
            if ui_tx.send(UiCommand::Hide).await.is_ok() {
                "OK hidden\n".to_owned()
            } else {
                "ERR UI closed\n".to_owned()
            }
        }
        Some(IpcRequest::Toggle) => {
            if ui_tx.send(UiCommand::Toggle).await.is_ok() {
                "OK toggled\n".to_owned()
            } else {
                "ERR UI closed\n".to_owned()
            }
        }
        Some(IpcRequest::Settings) => {
            if ui_tx.send(UiCommand::OpenSettings).await.is_ok() {
                "OK settings opened\n".to_owned()
            } else {
                "ERR UI closed\n".to_owned()
            }
        }
        Some(IpcRequest::Status) => status.format_status_line(),
        Some(IpcRequest::Quit) => {
            let _ = ui_tx.send(UiCommand::Quit).await;
            let _ = shutdown_tx.send(true);
            "OK quitting\n".to_owned()
        }
        None => format!("ERR unknown command '{}'\n", line.trim()),
    };

    if let Err(err) = write_half.write_all(response.as_bytes()).await {
        debug!("Lỗi gửi phản hồi IPC: {err}");
    }
    let _ = write_half.shutdown().await;
}
