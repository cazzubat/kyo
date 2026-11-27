use crate::protocol;

use libipc_rust::transport::Transport;
use std::error::Error;
use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command};
use std::time::{Duration, Instant};

struct Engine(Child);
impl Drop for Engine {
    fn drop(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(3);
        while Instant::now() < deadline {
            if self.0.try_wait().ok().flatten().is_some() {
                return;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        // SAFETY: this process created the child's dedicated process group.
        unsafe {
            libc::kill(-(self.0.id() as i32), libc::SIGKILL);
        }
        let _ = self.0.wait();
    }
}

pub struct Frame {
    pub url: String,
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}
pub enum Control {
    Close,
    Navigate(String),
    Resize(i32, i32),
    Back,
    Forward,
    Mouse {
        kind: u8,
        x: i32,
        y: i32,
        buttons: u8,
        wheel: f64,
    },
    Key {
        kind: u8,
        key: u8,
        modifiers: i32,
        code_point: u32,
    },
}
pub fn run(
    hub: PathBuf,
    profile: PathBuf,
    mut on_frame: impl FnMut(Frame) -> bool,
    controls: std::sync::mpsc::Receiver<Control>,
    maximum_duration: Option<Duration>,
) -> Result<(), Box<dyn Error>> {
    let hub = hub.canonicalize()?;
    if !profile.is_absolute() || profile.exists() {
        return Err("o perfil de teste deve ser um caminho absoluto que ainda não exista".into());
    }
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().mode(0o700).create(&profile)?;
    std::fs::DirBuilder::new().mode(0o700).create(profile.join("config"))?;
    let settings = serde_json::json!({
        "firstRunComplete": true,
        "crashReportSending": "never",
        "backgroundNetworking": { "enabled": false, "features": { "updateChecks": false } }
    });
    std::fs::write(
        profile.join("config/Settings.json"),
        serde_json::to_vec_pretty(&settings)?,
    )?;
    let (parent, child_socket) = UnixStream::pair()?;
    let descriptor = child_socket.as_raw_fd();
    let mut command = Command::new(hub);
    command
        .arg(format!("--ui-pid={}", std::process::id()))
        .arg(format!(
            "--ui-info={}",
            protocol::probe_ui_info()
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>()
        ))
        .arg("--profile-path")
        .arg(&profile)
        .arg("--force-cpu-painting")
        .env("SOCKET_TAKEOVER", format!("ipc:{descriptor}"));
    // SAFETY: only async-signal-safe setpgid and fcntl run in the child before exec.
    unsafe {
        command.pre_exec(move || {
            if libc::setpgid(0, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            let flags = libc::fcntl(descriptor, libc::F_GETFD);
            if flags < 0 || libc::fcntl(descriptor, libc::F_SETFD, flags & !libc::FD_CLOEXEC) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut engine = Engine(command.spawn()?);
    drop(child_socket);
    let transport = Transport::new(parent.into())?;
    transport.post_message(protocol::initialize_request(), vec![])?;
    transport.flush();
    let start = Instant::now();
    let result: Result<(), Box<dyn Error>> = 'receive: loop {
        let (messages, disconnected) = transport.take_incoming();
        for message in messages {
            if let Ok(state) = protocol::initial_state_prefix(message.bytes()) {
                let settings: serde_json::Value = serde_json::from_slice(&state.settings_json)?;
                println!(
                    "{}",
                    serde_json::json!({
                        "status": "initialize-response-received", "user_agent": state.user_agent,
                        "config_directory": String::from_utf8_lossy(&state.config_directory),
                        "data_directory": String::from_utf8_lossy(&state.data_directory),
                        "persists_sessions": state.persists_sessions,
                        "uses_sql_database": state.uses_sql_database,
                        "settings_received": settings.is_object()
                    })
                );
                break 'receive probe_view(&transport, &mut on_frame, &controls, maximum_duration);
            }
        }
        if disconnected || engine.0.try_wait()?.is_some() {
            break Err("Hub encerrou antes da confirmação do diagnóstico".into());
        }
        if start.elapsed() > Duration::from_secs(30) {
            break Err("tempo limite aguardando InitializeResponse".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    transport.close();
    result
}

fn post(transport: &Transport, encoder: libipc_rust::wire::Encoder) -> Result<(), Box<dyn Error>> {
    let (bytes, files) = encoder.finish();
    transport.post_message(bytes, files)?;
    transport.flush();
    Ok(())
}

fn probe_view(
    transport: &Transport,
    on_frame: &mut impl FnMut(Frame) -> bool,
    controls: &std::sync::mpsc::Receiver<Control>,
    maximum_duration: Option<Duration>,
) -> Result<(), Box<dyn Error>> {
    use crate::frame::CpuBackingStore;
    use libipc_rust::wire::{Decoder, decode_message_header};
    use std::collections::HashMap;
    post(transport, protocol::hub_request("ui_did_start"))?;
    transport.post_message(protocol::create_view_request(), vec![])?;
    transport.flush();
    let start = Instant::now();
    let mut stores = HashMap::new();
    let mut front = None;
    let mut active_view = None;
    let mut current_url = String::from("about:blank");
    let mut input_id = 0_u64;
    loop {
        let (messages, gone) = transport.take_incoming();
        for message in messages {
            let (bytes, attachments) = message.into_parts();
            let mut d = Decoder::new(bytes.as_ref(), attachments);
            let (magic, id) = decode_message_header(&mut d).map_err(|e| format!("header: {e:?}"))?;
            if std::env::var_os("KYO_TRACE_IPC").is_some() {
                let source = include_str!("../../Services/Hub/HubClient.ipc");
                let name = source
                    .split("endpoint HubClient")
                    .nth(1)
                    .unwrap()
                    .lines()
                    .map(str::trim)
                    .filter(|line| line.contains("=|") && !line.starts_with("//"))
                    .nth((id - 1).max(0) as usize)
                    .unwrap_or("response");
                eprintln!("IPC {magic:#x}/{id}: {name}");
            }
            if magic == protocol::endpoint_magic("HubServer") && id == 4 {
                let view: u64 = d.decode().map_err(|e| format!("view: {e:?}"))?;
                active_view = Some(view);
                let mut visibility = protocol::hub_request("view_set_system_visibility_state");
                visibility.encode(&view).unwrap();
                visibility.encode(&0_i32).unwrap();
                post(transport, visibility)?;
                for name in [
                    "view_set_presents_from_cpu_memory",
                    "view_set_current_tab_of_window",
                    "view_set_has_system_focus",
                ] {
                    let mut e = protocol::hub_request(name);
                    e.encode(&view).unwrap();
                    e.encode(&true).unwrap();
                    post(transport, e)?;
                }
                let mut e = protocol::hub_request("view_set_viewport");
                e.encode(&view).unwrap();
                e.encode(&800_i32).unwrap();
                e.encode(&600_i32).unwrap();
                e.encode(&1.0_f64).unwrap();
                post(transport, e)?;
                let mut e = protocol::hub_request("view_load_html");
                e.encode(&view).unwrap();
                e.encode(&libipc_rust::wire::ByteString(b"<!doctype html><meta charset=utf-8><title>Kyo</title><body style='background:#16131d;color:#e2d8ff;font:32px sans-serif'><h1>Kyo</h1><p>Rust + Ladybird</p><input placeholder='Teste de texto'>".to_vec())).unwrap();
                post(transport, e)?;
            } else if magic == protocol::endpoint_magic("HubClient") {
                let is = |name| protocol::message_id("HubClient", name) == Some(id);
                if is("view_load_finish")
                    || is("view_navigation_load_finish")
                    || is("view_visited_page")
                    || is("view_state_changed")
                {
                    let _: u64 = d.decode().map_err(|e| format!("view: {e:?}"))?;
                    let url: libipc_rust::wire::ByteString = d.decode().map_err(|e| format!("url: {e:?}"))?;
                    current_url = String::from_utf8(url.0)?;
                } else if is("view_install_backing_stores") || is("view_add_backing_stores") {
                    let view: u64 = d.decode().map_err(|e| format!("view: {e:?}"))?;
                    if is("view_install_backing_stores") {
                        let _: u64 = d.decode().map_err(|e| format!("page: {e:?}"))?;
                        stores.clear();
                    }
                    let ids: Vec<i32> = d.decode().map_err(|e| format!("ids: {e:?}"))?;
                    let count: u32 = d.decode().map_err(|e| format!("count: {e:?}"))?;
                    if count as usize != ids.len() {
                        return Err("backing store counts differ".into());
                    }
                    for bitmap_id in ids {
                        let store = CpuBackingStore::decode(&mut d).map_err(|e| format!("bitmap: {e:?}"))?;
                        stores.insert((view, bitmap_id), store);
                    }
                } else if is("view_present_backing_store") {
                    let view: u64 = d.decode().map_err(|e| format!("view: {e:?}"))?;
                    let page: u64 = d.decode().map_err(|e| format!("page: {e:?}"))?;
                    let bitmap: i32 = d.decode().map_err(|e| format!("bitmap: {e:?}"))?;
                    let width: i32 = d.decode().map_err(|e| format!("width: {e:?}"))?;
                    let height: i32 = d.decode().map_err(|e| format!("height: {e:?}"))?;
                    let _ratio: f64 = d.decode().map_err(|e| format!("ratio: {e:?}"))?;
                    if let Some(store) = stores.get(&(view, bitmap)) {
                        let pixels = store.copy_rgba()?;
                        println!(
                            "{}",
                            serde_json::json!({"status":"cpu-frame-received","width":store.width,"height":store.height,"rgba_bytes":pixels.len()})
                        );
                        if let Some((previous_page, previous_bitmap)) = front.replace((page, bitmap)) {
                            let mut e = protocol::hub_request("release_backing_store");
                            e.encode(&previous_page).unwrap();
                            e.encode(&previous_bitmap).unwrap();
                            post(transport, e)?;
                        }
                        if width <= 0 || height <= 0 || width as u32 > store.width || height as u32 > store.height {
                            return Err("invalid presented rectangle".into());
                        }
                        let stride = store.width as usize * 4;
                        let mut cropped = Vec::with_capacity(width as usize * height as usize * 4);
                        for row in pixels.chunks_exact(stride).take(height as usize) {
                            cropped.extend_from_slice(&row[..width as usize * 4]);
                        }
                        let frame = Frame {
                            url: current_url.clone(),
                            width: width as u32,
                            height: height as u32,
                            pixels: cropped,
                        };
                        if !on_frame(frame) {
                            return Ok(());
                        }
                    }
                }
            }
        }
        if let Some(view) = active_view {
            loop {
                let control = match controls.try_recv() {
                    Ok(control) => control,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => return Ok(()),
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                };
                let e = match control {
                    Control::Close => return Ok(()),
                    Control::Navigate(url) => {
                        let url = crate::navigation::resolve(&url)?;
                        let mut e = protocol::hub_request("view_load");
                        e.encode(&view).unwrap();
                        e.encode(&libipc_rust::wire::ByteString(url.into_bytes())).unwrap();
                        e.encode(&false).unwrap(); // no blob URL entry
                        e.encode(&0_u8).unwrap(); // NavigationHistoryBehavior::Auto
                        e
                    }
                    Control::Resize(width, height) => {
                        let mut e = protocol::hub_request("view_set_viewport");
                        e.encode(&view).unwrap();
                        e.encode(&width.clamp(1, 16384)).unwrap();
                        e.encode(&height.clamp(1, 16384)).unwrap();
                        e.encode(&1.0_f64).unwrap();
                        e
                    }
                    Control::Back | Control::Forward => {
                        let mut e = protocol::hub_request("view_traverse_the_history_by_delta");
                        e.encode(&view).unwrap();
                        e.encode(&if matches!(control, Control::Back) {
                            -1_i32
                        } else {
                            1_i32
                        })
                        .unwrap();
                        e
                    }
                    Control::Key {
                        kind,
                        key,
                        modifiers,
                        code_point,
                    } => {
                        input_id += 1;
                        let mut e = protocol::hub_request("view_enqueue_key_event");
                        e.encode(&view).unwrap();
                        e.encode(&input_id).unwrap();
                        e.encode(&kind).unwrap();
                        e.encode(&key).unwrap();
                        e.encode(&modifiers).unwrap();
                        e.encode(&code_point).unwrap();
                        e.encode(&false).unwrap();
                        e.encode(&(kind == 0 && code_point >= 32 && modifiers & 3 == 0))
                            .unwrap();
                        e.encode(&false).unwrap();
                        e.encode(&Option::<u64>::None).unwrap();
                        e.encode(&input_id).unwrap();
                        e.encode(&0_u32).unwrap();
                        e.encode(&false).unwrap();
                        e
                    }
                    Control::Mouse {
                        kind,
                        x,
                        y,
                        buttons,
                        wheel,
                    } => {
                        input_id += 1;
                        let mut e = protocol::hub_request("view_enqueue_mouse_event");
                        e.encode(&view).unwrap();
                        e.encode(&input_id).unwrap();
                        e.encode(&kind).unwrap();
                        for n in [x, y, x, y] {
                            e.encode(&n).unwrap();
                        }
                        e.encode(&if kind == 0 || kind == 1 { 1_u8 } else { 0_u8 }).unwrap();
                        e.encode(&buttons).unwrap();
                        e.encode(&0_i32).unwrap();
                        for n in [0.0, wheel, 0.0, wheel] {
                            e.encode(&n).unwrap();
                        }
                        e.encode(&1_u8).unwrap();
                        e.encode(&0_u8).unwrap();
                        e.encode(&1_i32).unwrap();
                        e.encode(&false).unwrap();
                        e.encode(&input_id).unwrap();
                        for _ in 0..3 {
                            e.encode(&false).unwrap();
                        }
                        e
                    }
                };
                let (bytes, files) = e.finish();
                transport.post_message(bytes, files)?;
                transport.flush();
            }
        }
        if gone {
            return Err("Hub desconectou durante teste da página".into());
        }
        if maximum_duration.is_some_and(|limit| start.elapsed() > limit)
            || (stores.is_empty() && start.elapsed() > Duration::from_secs(30))
        {
            return Err("tempo limite aguardando frame CPU".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
