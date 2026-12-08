use crate::{chat::ChatMessage, runtime};
use serde::Deserialize;
use std::{
    io::{BufRead, BufReader},
    net::{TcpListener, TcpStream},
    sync::Once,
    time::Instant,
};

const BRIDGE_ADDRESS: &str = "127.0.0.1:38642";
const MAX_FRAME_BYTES: usize = 4096;

static START: Once = Once::new();

#[derive(Deserialize)]
struct IncomingMessage {
    platform: String,
    event_id: String,
    user_id: String,
    display_name: String,
    body: String,
}

pub fn start_once() {
    START.call_once(|| {
        std::thread::Builder::new()
            .name("pavo-chat-bridge".into())
            .spawn(run)
            .unwrap_or_else(|error| {
                log::error!("Pavo Chat: could not start local chat bridge: {error}");
                panic!("Pavo Chat local bridge thread failed");
            });
    });
}

fn run() {
    let listener = match TcpListener::bind(BRIDGE_ADDRESS) {
        Ok(listener) => listener,
        Err(error) => {
            log::error!("Pavo Chat: could not bind local chat bridge at {BRIDGE_ADDRESS}: {error}");
            return;
        }
    };
    log::info!("Pavo Chat: local message bridge listening on {BRIDGE_ADDRESS}");

    for connection in listener.incoming() {
        match connection {
            Ok(stream) => handle_connection(stream),
            Err(error) => log::warn!("Pavo Chat: local bridge accept failed: {error}"),
        }
    }
}

fn handle_connection(stream: TcpStream) {
    if !stream.peer_addr().is_ok_and(|address| address.ip().is_loopback()) {
        return;
    }
    let mut reader = BufReader::new(stream);
    let mut frame = String::new();
    let read = reader
        .by_ref()
        .take(MAX_FRAME_BYTES as u64)
        .read_line(&mut frame);
    if !matches!(read, Ok(length) if length > 0 && length < MAX_FRAME_BYTES) {
        return;
    }

    let incoming: IncomingMessage = match serde_json::from_str(&frame) {
        Ok(message) => message,
        Err(error) => {
            log::debug!("Pavo Chat: rejected malformed local message: {error}");
            return;
        }
    };

    let message = ChatMessage {
        platform: incoming.platform.trim().to_ascii_lowercase(),
        event_id: incoming.event_id,
        user_id: if incoming.user_id.trim().is_empty() {
            incoming.display_name.clone()
        } else {
            incoming.user_id
        },
        display_name: incoming.display_name,
        body: incoming.body,
        is_bot: false,
        is_owner: false,
    };
    let result = runtime::ingest(message, "", Instant::now());
    match result {
        runtime::IngestResult::MessageAccepted
        | runtime::IngestResult::Reply(_)
        | runtime::IngestResult::Redeem { .. } => {}
        runtime::IngestResult::Disabled
        | runtime::IngestResult::ProviderDisabled
        | runtime::IngestResult::DuplicateOrInvalid => {}
    }
}
