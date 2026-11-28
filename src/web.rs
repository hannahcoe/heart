use core::cell::RefCell;
use core::fmt::Write as FmtWrite;

use embassy_net::{Stack, tcp::TcpSocket};
use embassy_sync::{blocking_mutex::Mutex, blocking_mutex::raw::CriticalSectionRawMutex};
use embassy_time::{Duration, with_timeout};
use heapless::String;

use crate::output::{BeatContext, Death, SimulationEvent};
use crate::update::{Update, channel::UPDATE_CHANNEL};

const PAGE: &str = include_str!("../web/index.html");
const REQUEST_BUFFER_SIZE: usize = 512;
const SOCKET_BUFFER_SIZE: usize = 1024;
const JSON_CAPACITY: usize = 160;
const HEADER_CAPACITY: usize = 192;
const EVENT_HISTORY_CAPACITY: usize = 16;
const EVENT_RESPONSE_ITEMS: usize = 8;
const EVENT_RESPONSE_CAPACITY: usize = 2048;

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

#[derive(Clone, Copy)]
struct StoredEvent {
    sequence: u32,
    time_ms: u64,
    event: SimulationEvent,
}

#[derive(Clone, Copy)]
struct EventHistory {
    entries: [Option<StoredEvent>; EVENT_HISTORY_CAPACITY],
    next_index: usize,
    length: usize,
    next_sequence: u32,
    evicted: u32,
}

impl EventHistory {
    const fn new() -> Self {
        Self {
            entries: [None; EVENT_HISTORY_CAPACITY],
            next_index: 0,
            length: 0,
            next_sequence: 1,
            evicted: 0,
        }
    }

    fn push(&mut self, event: SimulationEvent) {
        self.entries[self.next_index] = Some(StoredEvent {
            sequence: self.next_sequence,
            time_ms: embassy_time::Instant::now().as_millis(),
            event,
        });
        self.next_sequence = self.next_sequence.saturating_add(1);
        self.next_index = (self.next_index + 1) % EVENT_HISTORY_CAPACITY;
        if self.length == EVENT_HISTORY_CAPACITY {
            self.evicted = self.evicted.saturating_add(1);
        } else {
            self.length += 1;
        }
    }
}

static EVENT_HISTORY: Mutex<CriticalSectionRawMutex, RefCell<EventHistory>> =
    Mutex::new(RefCell::new(EventHistory::new()));

pub fn record_simulation_event(event: SimulationEvent) {
    EVENT_HISTORY.lock(|history| history.borrow_mut().push(event));
}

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
                Some(b"/api/events") => {
                    let json = events_json();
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

fn events_json() -> String<EVENT_RESPONSE_CAPACITY> {
    let history = EVENT_HISTORY.lock(|history| *history.borrow());
    let mut json = String::new();
    let response_length = history.length.min(EVENT_RESPONSE_ITEMS);
    let _ = write!(
        json,
        "{{\"retained\":{},\"evicted\":{},\"events\":[",
        history.length, history.evicted
    );

    let oldest_index =
        (history.next_index + EVENT_HISTORY_CAPACITY - response_length) % EVENT_HISTORY_CAPACITY;
    for offset in 0..response_length {
        let index = (oldest_index + offset) % EVENT_HISTORY_CAPACITY;
        let Some(entry) = history.entries[index] else {
            continue;
        };
        if offset > 0 {
            let _ = json.push(',');
        }
        write_event_json(&mut json, entry);
    }

    let _ = json.push_str("]}");
    json
}

fn write_event_json(json: &mut String<EVENT_RESPONSE_CAPACITY>, entry: StoredEvent) {
    match entry.event {
        SimulationEvent::DropoutExpected {
            dropout_at,
            expected_at,
            amplitude,
        } => {
            let _ = write!(
                json,
                "{{\"seq\":{},\"time_ms\":{},\"type\":\"dropout_expected\",\"detail\":\"Heart output skipped; pacemaker impulse expected\",\"dropout_at_ms\":{},\"expected_at_ms\":{},\"expected_amplitude_mv\":{},\"heart_output_expected\":false}}",
                entry.sequence,
                entry.time_ms,
                dropout_at.as_millis(),
                expected_at.as_millis(),
                amplitude_8bit_to_mv(amplitude)
            );
        }
        SimulationEvent::PacemakerAccepted {
            time,
            dropout_at,
            expected_at,
            expected_amplitude,
            amplitude,
        } => {
            let _ = write!(
                json,
                "{{\"seq\":{},\"time_ms\":{},\"type\":\"pacemaker_accepted\",\"detail\":\"Pacemaker impulse accepted\",\"detected_ms\":{},\"dropout_at_ms\":{},\"expected_at_ms\":{},\"delay_ms\":{},\"expected_amplitude_mv\":{},\"measured_amplitude_mv\":{}}}",
                entry.sequence,
                entry.time_ms,
                time.as_millis(),
                dropout_at.as_millis(),
                expected_at.as_millis(),
                time.saturating_duration_since(dropout_at).as_millis(),
                amplitude_8bit_to_mv(expected_amplitude),
                normalized_amplitude_to_mv(amplitude)
            );
        }
        SimulationEvent::Shutdown { death, beat } => write_shutdown_json(json, entry, death, beat),
    }
}

fn write_shutdown_json(
    json: &mut String<EVENT_RESPONSE_CAPACITY>,
    entry: StoredEvent,
    death: Death,
    beat: Option<BeatContext>,
) {
    match death {
        Death::UnnecessaryPulse { time, value } => {
            let _ = write!(
                json,
                "{{\"seq\":{},\"time_ms\":{},\"type\":\"shutdown\",\"detail\":\"Unnecessary pacemaker impulse\",\"detected_ms\":{},\"measured_amplitude_mv\":{}",
                entry.sequence,
                entry.time_ms,
                time.as_millis(),
                normalized_amplitude_to_mv(value)
            );
            if let Some(beat) = beat {
                let _ = write!(
                    json,
                    ",\"delay_ms\":{}",
                    signed_delay_ms(time, beat.expected_at)
                );
                write_beat_context(json, Some(beat));
            }
            let _ = json.push('}');
        }
        Death::TooLate => write_shutdown_detail(
            json,
            entry,
            "shutdown",
            "Pacemaker impulse missing or too late",
            beat,
        ),
        Death::TooLong => write_shutdown_detail(
            json,
            entry,
            "shutdown",
            "Pacemaker pulse lasted too long",
            beat,
        ),
        Death::WrongAmplitude(value) => {
            let _ = write!(
                json,
                "{{\"seq\":{},\"time_ms\":{},\"type\":\"shutdown\",\"detail\":\"Pacemaker amplitude outside tolerance\",\"measured_amplitude_mv\":{}",
                entry.sequence,
                entry.time_ms,
                normalized_amplitude_to_mv(value)
            );
            write_beat_context(json, beat);
            let _ = json.push('}');
        }
        Death::OldAge => write_shutdown_detail(
            json,
            entry,
            "anomaly",
            "Unexpected OldAge: cardiac model ended; this indicates a model bug",
            beat,
        ),
    }
}

fn write_shutdown_detail(
    json: &mut String<EVENT_RESPONSE_CAPACITY>,
    entry: StoredEvent,
    kind: &str,
    detail: &str,
    beat: Option<BeatContext>,
) {
    let _ = write!(
        json,
        "{{\"seq\":{},\"time_ms\":{},\"type\":\"{kind}\",\"detail\":\"{detail}\"",
        entry.sequence, entry.time_ms
    );
    write_beat_context(json, beat);
    let _ = json.push('}');
}

fn write_beat_context(json: &mut String<EVENT_RESPONSE_CAPACITY>, beat: Option<BeatContext>) {
    if let Some(beat) = beat {
        let _ = write!(
            json,
            ",\"expected_at_ms\":{},\"expected_amplitude_mv\":{},\"heart_output_expected\":{}",
            beat.expected_at.as_millis(),
            amplitude_8bit_to_mv(beat.amplitude),
            beat.output
        );
    }
}

fn amplitude_8bit_to_mv(amplitude: u8) -> u16 {
    ((amplitude as u32 * 5_000 + u8::MAX as u32 / 2) / u8::MAX as u32) as u16
}

fn normalized_amplitude_to_mv(amplitude: u16) -> u16 {
    ((amplitude as u32 * 5_000 + 32_768) / 65_536) as u16
}

fn signed_delay_ms(actual: embassy_time::Instant, expected: embassy_time::Instant) -> i32 {
    if actual >= expected {
        actual
            .saturating_duration_since(expected)
            .as_millis()
            .min(i32::MAX as u64) as i32
    } else {
        -(expected
            .saturating_duration_since(actual)
            .as_millis()
            .min(i32::MAX as u64) as i32)
    }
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
