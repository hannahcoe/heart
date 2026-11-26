use core::cell::RefCell;
use core::fmt::Write as FmtWrite;

use embassy_net::{Stack, tcp::TcpSocket};
use embassy_sync::{blocking_mutex::Mutex, blocking_mutex::raw::CriticalSectionRawMutex};
use embassy_time::{Duration, with_timeout};
use heapless::String;

use crate::update::{Update, channel::UPDATE_CHANNEL};

const PAGE: &str = include_str!("../web/index.html");
const REQUEST_BUFFER_SIZE: usize = 512;
const SOCKET_BUFFER_SIZE: usize = 1024;
const JSON_CAPACITY: usize = 160;
const HEADER_CAPACITY: usize = 192;

#[derive(Clone, Copy, Default)]
struct Telemetry {
    has_update: bool,
    finished: bool,
    beat_count: u32,
    value: u8,
    output: bool,
    delta_ms: u16,
}

static TELEMETRY: Mutex<CriticalSectionRawMutex, RefCell<Telemetry>> =
    Mutex::new(RefCell::new(Telemetry {
        has_update: false,
        finished: false,
        beat_count: 0,
        value: 0,
        output: false,
        delta_ms: 0,
    }));

struct WebServer {
    stack: Stack<'static>,
}

impl WebServer {
    async fn start(&self) {
        loop {
            let mut rx_buffer = [0; SOCKET_BUFFER_SIZE];
            let mut tx_buffer = [0; SOCKET_BUFFER_SIZE];
            let mut socket = TcpSocket::new(self.stack, &mut rx_buffer, &mut tx_buffer);

            if socket.accept(80).await.is_err() {
                continue;
            }

            let mut request = [0; REQUEST_BUFFER_SIZE];
            let mut request_len = 0;
            while request_len < request.len() {
                let read = with_timeout(
                    Duration::from_secs(3),
                    socket.read(&mut request[request_len..]),
                )
                .await;

                let Ok(Ok(read)) = read else {
                    break;
                };
                if read == 0 {
                    break;
                }

                request_len += read;
                if request[..request_len]
                    .windows(4)
                    .any(|window| window == b"\r\n\r\n")
                {
                    break;
                }
            }

            match request_path(&request[..request_len]) {
                Some(b"/") | Some(b"/index.html") => {
                    send_response(
                        &mut socket,
                        "200 OK",
                        "text/html; charset=utf-8",
                        PAGE.as_bytes(),
                    )
                    .await;
                }
                Some(b"/api/status") => {
                    let json = status_json();
                    send_response(
                        &mut socket,
                        "200 OK",
                        "application/json; charset=utf-8",
                        json.as_bytes(),
                    )
                    .await;
                }
                _ => {
                    send_response(
                        &mut socket,
                        "404 Not Found",
                        "text/plain; charset=utf-8",
                        b"Not found\n",
                    )
                    .await;
                }
            }
            let _ = socket.flush().await;
            socket.close();
        }
    }
}

fn request_path(request: &[u8]) -> Option<&[u8]> {
    let line_end = request
        .windows(2)
        .position(|window| window == b"\r\n")
        .unwrap_or(request.len());
    let mut parts = request[..line_end].split(|byte| *byte == b' ');

    if parts.next() != Some(b"GET".as_slice()) {
        return None;
    }

    parts.next()
}

async fn send_response(socket: &mut TcpSocket<'_>, status: &str, content_type: &str, body: &[u8]) {
    let mut headers = String::<HEADER_CAPACITY>::new();
    let _ = write!(
        headers,
        "HTTP/1.0 {status}\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    );
    write_all(socket, headers.as_bytes()).await;
    write_all(socket, body).await;
}

fn status_json() -> String<JSON_CAPACITY> {
    let telemetry = TELEMETRY.lock(|value| *value.borrow());
    let mut json = String::new();
    let status = if telemetry.finished {
        "finished"
    } else if telemetry.has_update {
        "running"
    } else {
        "waiting"
    };

    if telemetry.has_update {
        let _ = write!(
            json,
            "{{\"status\":\"{status}\",\"beats\":{},\"value\":{},\"output\":{},\"delta_ms\":{}}}",
            telemetry.beat_count, telemetry.value, telemetry.output, telemetry.delta_ms
        );
    } else {
        let _ = write!(
            json,
            "{{\"status\":\"{status}\",\"beats\":{},\"value\":null,\"output\":null,\"delta_ms\":null}}",
            telemetry.beat_count
        );
    }

    json
}

fn record_update(update: Update) {
    TELEMETRY.lock(|value| {
        let mut telemetry = value.borrow_mut();
        match update {
            Update::NewBeat {
                value,
                output,
                delta_ms,
            } => {
                telemetry.has_update = true;
                telemetry.beat_count = telemetry.beat_count.saturating_add(1);
                telemetry.value = value;
                telemetry.output = output;
                telemetry.delta_ms = delta_ms;
            }
            Update::Death(_) => telemetry.finished = true,
        }
    });
}

#[embassy_executor::task]
pub(crate) async fn telemetry_task() {
    let mut subscriber = UPDATE_CHANNEL.subscriber().unwrap();
    loop {
        record_update(subscriber.next_message_pure().await);
    }
}

async fn write_all(socket: &mut TcpSocket<'_>, mut bytes: &[u8]) {
    while !bytes.is_empty() {
        match socket.write(bytes).await {
            Ok(0) | Err(_) => return,
            Ok(written) => bytes = &bytes[written..],
        }
    }
}

#[embassy_executor::task]
pub(crate) async fn server_task(stack: Stack<'static>) {
    WebServer { stack }.start().await;
}
