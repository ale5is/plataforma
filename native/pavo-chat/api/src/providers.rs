//! Native provider transports for Pavo Chat.
//! The client connects directly from the mod; no PavoTTS process or local relay is used.

use crate::{chat::ChatMessage, commands, runtime, settings::{self, ProviderSettings, Settings}};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::{
    sync::{atomic::{AtomicBool, Ordering}, Once},
    time::{Duration, Instant},
};
use tokio_tungstenite::{
    connect_async,
    tungstenite::{client::IntoClientRequest, http::HeaderValue, Message},
};

static START: Once = Once::new();
static STOPPING: AtomicBool = AtomicBool::new(false);

pub fn stop() { STOPPING.store(true, Ordering::Release); }

pub fn start_once() {
    START.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("pavo-chat-providers".into())
            .spawn(|| {
                let runtime = tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(3)
                    .enable_all()
                    .thread_name("pavo-chat-net")
                    .build();
                match runtime {
                    Ok(runtime) => runtime.block_on(async {
                        tokio::join!(twitch_loop(), kick_loop(), youtube_loop());
                    }),
                    Err(error) => log::error!("Pavo Chat: could not start provider runtime: {error}"),
                }
            })
            .map_err(|error| log::error!("Pavo Chat: could not spawn provider runtime: {error}"));
    });
}

fn active(provider: &ProviderSettings, global: &Settings) -> bool {
    !STOPPING.load(Ordering::Acquire) && commands::enabled() && global.chat.enabled && provider.enabled && !provider.channel.trim().is_empty()
}

fn unchanged(platform: &str, initial: &ProviderSettings) -> bool {
    let current = settings::current();
    let provider = match platform {
        "twitch" => &current.twitch,
        "kick" => &current.kick,
        "youtube" => &current.youtube,
        _ => return false,
    };
    !STOPPING.load(Ordering::Acquire) && commands::enabled() && current.chat.enabled && provider.enabled && provider.channel == initial.channel
}

fn emit(platform: &str, event_id: String, user_id: String, display_name: String, body: String, is_bot: bool, is_owner: bool) {
    if STOPPING.load(Ordering::Acquire) { return; }
    let message = ChatMessage {
        platform: platform.to_owned(),
        event_id,
        user_id,
        display_name,
        body,
        is_bot,
        is_owner,
    };
    let _ = runtime::ingest(message, "", Instant::now());
}

async fn pause_or_changed(platform: &str, initial: &ProviderSettings, duration: Duration) -> bool {
    tokio::select! {
        _ = tokio::time::sleep(duration) => unchanged(platform, initial),
    }
}

async fn twitch_loop() {
    loop {
        if STOPPING.load(Ordering::Acquire) { break; }
        let config = settings::current();
        let provider = config.twitch.clone();
        if !active(&provider, &config) {
            tokio::time::sleep(Duration::from_secs(3)).await;
            continue;
        }
        let Some(channel) = normalize_twitch_channel(&provider.channel) else {
            log::warn!("Pavo Chat: invalid Twitch channel configured");
            let _ = pause_or_changed("twitch", &provider, Duration::from_secs(10)).await;
            continue;
        };
        log::info!("Pavo Chat: connecting to Twitch chat for #{channel}");
        match tokio::time::timeout(Duration::from_secs(15), connect_async("wss://irc-ws.chat.twitch.tv:443")).await.unwrap_or_else(|_| Err(tokio_tungstenite::tungstenite::Error::Io(std::io::Error::new(std::io::ErrorKind::TimedOut, "Twitch connect timeout")))) {
            Ok((socket, _)) => {
                let (mut write, mut read) = socket.split();
                let nick = format!("justinfan{}", 100_000_000u32 + (std::process::id() % 899_999_999));
                let commands = [
                    "PASS SCHMOOPIIE\r\n".to_owned(),
                    format!("NICK {nick}\r\n"),
                    "CAP REQ :twitch.tv/tags twitch.tv/commands\r\n".to_owned(),
                    format!("JOIN #{channel}\r\n"),
                ];
                let connected_at = Instant::now();
                let mut authenticated = false;
                let mut failed = false;
                for command in commands {
                    if write.send(Message::Text(command.into())).await.is_err() {
                        failed = true;
                        break;
                    }
                }
                if !failed {
                    log::info!("Pavo Chat: Twitch IRC connected to #{channel}");
                    loop {
                        tokio::select! {
                            incoming = read.next() => {
                                let Some(Ok(frame)) = incoming else { break; };
                                match frame {
                                    Message::Text(text) => {
                                        for line in text.lines() {
                                            if line.contains(" 001 ") { authenticated = true; }
                                            if line.starts_with("PING ") {
                                                let pong = line.replacen("PING", "PONG", 1) + "\r\n";
                                                let _ = write.send(Message::Text(pong.into())).await;
                                                continue;
                                            }
                                            if let Some(parsed) = parse_twitch_privmsg(line) {
                                                emit("twitch", parsed.0, parsed.1, parsed.2, parsed.3, parsed.4, parsed.5);
                                            }
                                        }
                                    }
                                    Message::Ping(payload) => { let _ = write.send(Message::Pong(payload)).await; }
                                    Message::Close(_) => break,
                                    _ => {}
                                }
                            }
                            _ = tokio::time::sleep(Duration::from_secs(2)) => {
                                if !unchanged("twitch", &provider)
                                    || (!authenticated && connected_at.elapsed() >= Duration::from_secs(15)) {
                                    break;
                                }
                            }
                        }
                    }
                }
            }
            Err(error) => log::warn!("Pavo Chat: Twitch connection failed: {error}"),
        }
        let _ = pause_or_changed("twitch", &provider, Duration::from_secs(4)).await;
    }
}

fn parse_twitch_privmsg(line: &str) -> Option<(String, String, String, String, bool, bool)> {
    if !line.contains(" PRIVMSG ") { return None; }
    let mut event_id = String::new();
    let mut user_id = String::new();
    let mut display_name = String::new();
    let mut room_id = String::new();
    let mut badges = String::new();
    let mut is_bot = false;
    let mut rest = line;
    if let Some(after_at) = rest.strip_prefix('@') {
        let (tags, tail) = after_at.split_once(' ')?;
        rest = tail;
        for tag in tags.split(';') {
            if let Some(value) = tag.strip_prefix("id=") { event_id = value.to_owned(); }
            if let Some(value) = tag.strip_prefix("user-id=") { user_id = value.to_owned(); }
            if let Some(value) = tag.strip_prefix("room-id=") { room_id = value.to_owned(); }
            if let Some(value) = tag.strip_prefix("badges=") { badges = value.to_owned(); }
            if let Some(value) = tag.strip_prefix("display-name=") {
                display_name = value.replace("\\\\s", " ").replace("\\s", " ");
            }
            if let Some(value) = tag.strip_prefix("user-type=") {
                is_bot |= value.eq_ignore_ascii_case("bot");
            }
            if let Some(value) = tag.strip_prefix("is-bot=") {
                is_bot |= value == "1" || value.eq_ignore_ascii_case("true");
            }
        }
    }
    let marker = rest.find(" PRIVMSG ")?;
    let prefix = rest.strip_prefix(':')?.get(..marker.saturating_sub(1))?;
    let nick = prefix.split('!').next().unwrap_or(prefix);
    let body = rest.get(marker..)?.split_once(" :")?.1.trim_end_matches('\r').to_owned();
    if display_name.is_empty() { display_name = nick.to_owned(); }
    if user_id.is_empty() { user_id = nick.to_ascii_lowercase(); }
    if event_id.is_empty() {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos()).unwrap_or_default();
        event_id = format!("{user_id}:{nonce}");
    }
    if body.trim().is_empty() { return None; }
    let is_owner = badges.split(',').any(|badge| badge.starts_with("broadcaster/"))
        || (!room_id.is_empty() && user_id == room_id);
    Some((event_id, user_id, display_name, body, is_bot, is_owner))
}

async fn kick_loop() {
    let client = match reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (compatible; PavoHorizon/1.0)")
        .timeout(Duration::from_secs(20))
        .build() {
        Ok(client) => client,
        Err(error) => { log::error!("Pavo Chat: could not create Kick HTTP client: {error}"); return; }
    };
    loop {
        if STOPPING.load(Ordering::Acquire) { break; }
        let config = settings::current();
        let provider = config.kick.clone();
        if !active(&provider, &config) {
            tokio::time::sleep(Duration::from_secs(3)).await;
            continue;
        }
        let Some(slug) = normalize_kick_channel(&provider.channel) else {
            log::warn!("Pavo Chat: invalid Kick channel configured");
            let _ = pause_or_changed("kick", &provider, Duration::from_secs(10)).await;
            continue;
        };
        let Some(room_id) = lookup_kick_chatroom(&client, &slug).await else {
            let _ = pause_or_changed("kick", &provider, Duration::from_secs(10)).await;
            continue;
        };

        // Kick's public-channel Pusher transport. Its documented Events API is
        // webhook-only and requires a publicly reachable callback.
        let ws_url = "wss://ws-us2.pusher.com/app/34bf7a0ff419a2a775b9?protocol=7&client=js&version=8.5.0&flash=false";
        let mut request = match ws_url.into_client_request() {
            Ok(request) => request,
            Err(error) => {
                log::warn!("Pavo Chat: invalid Kick Pusher WebSocket request: {error}");
                continue;
            }
        };
        request.headers_mut().insert("Origin", HeaderValue::from_static("https://kick.com"));
        request.headers_mut().insert("User-Agent", HeaderValue::from_static("Mozilla/5.0"));
        match tokio::time::timeout(Duration::from_secs(15), connect_async(request)).await.unwrap_or_else(|_| Err(tokio_tungstenite::tungstenite::Error::Io(std::io::Error::new(std::io::ErrorKind::TimedOut, "Kick connect timeout")))) {
            Ok((socket, _)) => {
                let (mut write, mut read) = socket.split();
                let mut subscribed = false;
                let connected_at = Instant::now();
                let mut last_activity = Instant::now();
                let mut heartbeat = tokio::time::interval(Duration::from_secs(30));
                loop {
                    tokio::select! {
                        incoming = read.next() => {
                            let Some(Ok(frame)) = incoming else { break; };
                            last_activity = Instant::now();
                            match frame {
                                Message::Text(text) => {
                                    if let Ok(value) = serde_json::from_str::<Value>(&text) {
                                        let event = value.get("event").and_then(Value::as_str).unwrap_or("");
                                        let data = parse_embedded_json(value.get("data"));
                                        if event == "pusher:connection_established" {
                                            let subscribe = json!({
                                                "event": "pusher:subscribe",
                                                "data": { "auth": "", "channel": format!("chatrooms.{room_id}.v2") }
                                            });
                                            let _ = write.send(Message::Text(subscribe.to_string().into())).await;
                                        } else if event == "pusher_internal:subscription_succeeded" {
                                            subscribed = true;
                                            log::info!("Pavo Chat: Kick chat connected for {slug}");
                                        } else if event == "pusher:ping" {
                                            let pong = json!({"event":"pusher:pong","data":{}});
                                            let _ = write.send(Message::Text(pong.to_string().into())).await;
                                        } else if event.to_ascii_lowercase().contains("chatmessage") && subscribed {
                                            if let Some(parsed) = parse_kick_message(&data, &text) {
                                                emit("kick", parsed.0, parsed.1, parsed.2, parsed.3, parsed.4, parsed.5);
                                            }
                                        }
                                    }
                                }
                                Message::Ping(payload) => { let _ = write.send(Message::Pong(payload)).await; }
                                Message::Close(_) => break,
                                _ => {}
                            }
                        }
                        _ = heartbeat.tick() => {
                            if (!subscribed && connected_at.elapsed() >= Duration::from_secs(20))
                                || last_activity.elapsed() >= Duration::from_secs(90) {
                                log::warn!("Pavo Chat: Kick Pusher heartbeat/handshake timed out");
                                break;
                            }
                            let ping = json!({"event":"pusher:ping","data":{}});
                            if write.send(Message::Text(ping.to_string().into())).await.is_err() {
                                break;
                            }
                        }
                        _ = tokio::time::sleep(Duration::from_secs(2)) => {
                            if !unchanged("kick", &provider) { break; }
                        }
                    }
                }
            }
            Err(error) => log::warn!("Pavo Chat: Kick WebSocket failed: {error}"),
        }
        let _ = pause_or_changed("kick", &provider, Duration::from_secs(5)).await;
    }
}

fn normalize_twitch_channel(input: &str) -> Option<String> {
    let mut channel = input.trim().to_owned();
    if channel.starts_with("http://") || channel.starts_with("https://") {
        let url = reqwest::Url::parse(&channel).ok()?;
        channel = url.path().trim_matches('/').split('/').next()?.to_owned();
    }
    let channel = channel.trim_start_matches('#').trim_start_matches('@').to_ascii_lowercase();
    (!channel.is_empty() && channel.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        .then_some(channel)
}

fn normalize_kick_channel(input: &str) -> Option<String> {
    let mut channel = input.trim().to_owned();
    if channel.starts_with("http://") || channel.starts_with("https://") {
        let url = reqwest::Url::parse(&channel).ok()?;
        channel = url.path().trim_matches('/').split('/').next()?.to_owned();
    }
    let channel = channel.trim_start_matches('@').to_owned();
    (!channel.is_empty() && channel.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-'))
        .then_some(channel)
}

fn json_u64(value: Option<&Value>) -> Option<u64> {
    value.and_then(|value| value.as_u64().or_else(|| value.as_str()?.parse().ok()))
}

async fn lookup_kick_chatroom(client: &reqwest::Client, slug: &str) -> Option<u64> {
    // Keep the same compatibility fallback order as the working PavoTTS Native client.
    let paths = [
        format!("/api/v2/channels/{slug}/chatroom"),
        format!("/api/v2/channels/{slug}"),
        format!("/api/v1/channels/{slug}"),
    ];
    for path in paths {
        let url = format!("https://kick.com{path}");
        let response = match client.get(url)
            .header("Accept", "application/json")
            .header("Origin", "https://kick.com")
            .header("Referer", "https://kick.com/")
            .send().await {
            Ok(response) if response.status().is_success() => response,
            Ok(response) => {
                log::debug!("Pavo Chat: Kick lookup {path} returned HTTP {}", response.status());
                continue;
            }
            Err(error) => {
                log::debug!("Pavo Chat: Kick lookup {path} failed: {error}");
                continue;
            }
        };
        let Ok(value) = response.json::<Value>().await else { continue; };
        let room = value.get("chatroom").unwrap_or(&value);
        if let Some(id) = json_u64(room.get("id"))
            .or_else(|| json_u64(value.get("chatroom_id"))) {
            return Some(id);
        }
    }
    log::warn!("Pavo Chat: Kick did not return a usable chatroom ID for {slug}");
    None
}

fn parse_embedded_json(value: Option<&Value>) -> Value {
    match value {
        Some(Value::String(text)) => serde_json::from_str(text).unwrap_or(Value::Null),
        Some(value) => value.clone(),
        None => Value::Null,
    }
}

fn parse_kick_message(data: &Value, raw: &str) -> Option<(String, String, String, String, bool, bool)> {
    let sender = data.get("sender")?;
    let name = sender.get("username").and_then(Value::as_str)
        .or_else(|| sender.get("slug").and_then(Value::as_str))?.to_owned();
    let body = data.get("content").and_then(Value::as_str)?.trim().to_owned();
    if body.is_empty() { return None; }
    let user_id = json_u64(sender.get("id")).map(|v| v.to_string())
        .or_else(|| sender.get("id").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| name.to_ascii_lowercase());
    let event_id = data.get("id").map(|id| {
        id.as_str().map(str::to_owned).unwrap_or_else(|| id.to_string())
    }).filter(|id| !id.is_empty()).unwrap_or_else(|| {
        let nonce = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos()).unwrap_or(raw.len() as u128);
        format!("{user_id}:{nonce}")
    });
    let is_bot = ["is_bot", "isBot", "bot"].iter().any(|key| {
        sender.get(*key).and_then(Value::as_bool) == Some(true)
    });
    let is_owner = ["is_channel_owner", "isChannelOwner", "is_broadcaster", "isBroadcaster"].iter().any(|key| {
        sender.get(*key).and_then(Value::as_bool) == Some(true)
    }) || sender.get("role").and_then(Value::as_str)
        .is_some_and(|role| role.eq_ignore_ascii_case("owner") || role.eq_ignore_ascii_case("broadcaster"));
    Some((event_id, user_id, name, body, is_bot, is_owner))
}

async fn youtube_loop() {
    let client = match reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131 Safari/537.36")
        .timeout(Duration::from_secs(25))
        .redirect(reqwest::redirect::Policy::limited(10))
        .build() {
        Ok(client) => client,
        Err(error) => { log::error!("Pavo Chat: could not create YouTube HTTP client: {error}"); return; }
    };
    loop {
        if STOPPING.load(Ordering::Acquire) { break; }
        let config = settings::current();
        let provider = config.youtube.clone();
        if !active(&provider, &config) {
            tokio::time::sleep(Duration::from_secs(3)).await;
            continue;
        }
        match youtube_session(&client, &provider.channel).await {
            Ok((mut context, api_key, mut continuation)) => {
                log::info!("Pavo Chat: YouTube live chat session opened for {}", provider.channel);
                let mut baseline = true;
                let mut seen = std::collections::HashSet::new();
                loop {
                    if !unchanged("youtube", &provider) { break; }
                    let url = format!("https://www.youtube.com/youtubei/v1/live_chat/get_live_chat?key={api_key}&prettyPrint=false");
                    let mut request = client.post(url).header("Content-Type", "application/json")
                        .header("Origin", "https://www.youtube.com")
                        .header("X-YouTube-Client-Name", "1");
                    if let Some(version) = context.pointer("/client/clientVersion").and_then(Value::as_str) {
                        request = request.header("X-YouTube-Client-Version", version);
                    }
                    if let Some(visitor) = context.pointer("/client/visitorData").and_then(Value::as_str) {
                        request = request.header("X-Goog-Visitor-Id", visitor);
                    }
                    let response = request.json(&json!({"context": context, "continuation": continuation}))
                        .send().await;
                    let value = match response {
                        Ok(response) if response.status().is_success() => match response.json::<Value>().await {
                            Ok(value) => value,
                            Err(error) => { log::warn!("Pavo Chat: YouTube returned invalid JSON: {error}"); break; }
                        },
                        Ok(response) => { log::warn!("Pavo Chat: YouTube chat returned HTTP {}", response.status()); break; }
                        Err(error) => { log::warn!("Pavo Chat: YouTube chat request failed: {error}"); break; }
                    };
                    update_youtube_context(&mut context, &value);
                    let mut found = Vec::new();
                    collect_youtube_messages(&value, &mut found);
                    for (id, user_id, name, body, is_bot, is_owner) in found {
                        if id.is_empty() || !seen.insert(id.clone()) { continue; }
                        if seen.len() > 2048 { seen.clear(); seen.insert(id.clone()); }
                        if !baseline { emit("youtube", id, user_id, name, body, is_bot, is_owner); }
                    }
                    baseline = false;
                    let Some((next, delay)) = find_continuation_with_delay(&value) else {
                        log::warn!("Pavo Chat: YouTube response did not include a continuation; reconnecting");
                        break;
                    };
                    continuation = next;
                    tokio::time::sleep(delay).await;
                }
            }
            Err(error) => log::warn!("Pavo Chat: YouTube discovery failed: {error}"),
        }
        let _ = pause_or_changed("youtube", &provider, Duration::from_secs(12)).await;
    }
}

async fn youtube_session(client: &reqwest::Client, channel: &str) -> Result<(Value, String, String), String> {
    let channel = normalize_youtube_channel(channel)?;
    let page = client.get(format!("https://www.youtube.com/{channel}"))
        .header("Accept-Language", "es-AR,es;q=0.9,en;q=0.8")
        .send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|e| e.to_string())?;
    let html = page.text().await.map_err(|e| e.to_string())?;
    let initial = extract_embedded_json(&html, &[
        "var ytInitialData = ", "ytInitialData = ",
        "window[\"ytInitialData\"] = ", "window.ytInitialData = "
    ]).ok_or_else(|| "could not locate ytInitialData on the channel page".to_owned())?;
    let ytcfg = extract_merged_embedded_objects(&html, &["ytcfg.set(", "ytcfg.set (", "ytcfg.data_ = "])
        .ok_or_else(|| "could not locate YouTube client configuration".to_owned())?;
    let api_key = ytcfg.get("INNERTUBE_API_KEY").and_then(Value::as_str)
        .ok_or_else(|| "YouTube did not expose its InnerTube API key".to_owned())?.to_owned();
    let mut context = ytcfg.get("INNERTUBE_CONTEXT").cloned()
        .ok_or_else(|| "YouTube did not expose its InnerTube context".to_owned())?;

    let channel_id = if let Some(id) = channel.strip_prefix("channel/") {
        id.to_owned()
    } else if let Some(id) = find_youtube_channel_id(&initial) {
        id
    } else {
        let handle = channel.trim_start_matches('@');
        let body = json!({
            "context": context,
            "url": format!("https://www.youtube.com/@{handle}")
        });
        let response = youtube_post(client, &context,
            format!("https://www.youtube.com/youtubei/v1/navigation/resolve_url?key={api_key}&prettyPrint=false"))
            .json(&body).send().await.map_err(|e| e.to_string())?
            .error_for_status().map_err(|e| e.to_string())?;
        let resolved = response.json::<Value>().await.map_err(|e| e.to_string())?;
        update_youtube_context(&mut context, &resolved);
        resolved.pointer("/endpoint/browseEndpoint/browseId").and_then(Value::as_str)
            .filter(|id| id.starts_with("UC") && id.len() == 24)
            .ok_or_else(|| "YouTube could not resolve the configured channel handle".to_owned())?.to_owned()
    };
    if !channel_id.starts_with("UC") || channel_id.len() != 24 {
        return Err("YouTube returned an invalid channel ID".into());
    }

    let browse_body = json!({
        "context": context,
        "browseId": channel_id,
        "params": "EgdzdHJlYW1z8gYECgJ6AA%3D%3D"
    });
    let browse_response = youtube_post(client, &context,
        format!("https://www.youtube.com/youtubei/v1/browse?key={api_key}&prettyPrint=false"))
        .json(&browse_body).send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|e| e.to_string())?;
    let browse = browse_response.json::<Value>().await.map_err(|e| e.to_string())?;
    update_youtube_context(&mut context, &browse);
    let video_id = find_live_video_id(&browse)
        .ok_or_else(|| "the configured YouTube channel has no LIVE broadcast".to_owned())?;

    let next_body = json!({"context": context, "videoId": video_id});
    let next_response = youtube_post(client, &context,
        format!("https://www.youtube.com/youtubei/v1/next?key={api_key}&prettyPrint=false"))
        .json(&next_body).send().await.map_err(|e| e.to_string())?
        .error_for_status().map_err(|e| e.to_string())?;
    let next = next_response.json::<Value>().await.map_err(|e| e.to_string())?;
    update_youtube_context(&mut context, &next);
    if let Some(owner_id) = find_youtube_video_owner_channel_id(&next) {
        if owner_id != channel_id {
            return Err("YouTube returned a live video owned by a different channel".into());
        }
    } else {
        return Err("YouTube could not verify the owner of the live video".into());
    }
    let renderer = find_live_chat_renderer(&next)
        .ok_or_else(|| "YouTube did not expose an active live chat renderer".to_owned())?;
    let continuation = find_continuation(&renderer)
        .ok_or_else(|| "YouTube live chat has no continuation token".to_owned())?;
    Ok((context, api_key, continuation))
}

fn update_youtube_context(context: &mut Value, response: &Value) {
    let Some(visitor) = response.pointer("/responseContext/visitorData").and_then(Value::as_str) else {
        return;
    };
    if let Some(client) = context.get_mut("client").and_then(Value::as_object_mut) {
        client.insert("visitorData".to_owned(), Value::String(visitor.to_owned()));
    }
}

fn youtube_post(client: &reqwest::Client, context: &Value, url: String) -> reqwest::RequestBuilder {
    let mut request = client.post(url)
        .header("Content-Type", "application/json")
        .header("Origin", "https://www.youtube.com")
        .header("X-YouTube-Client-Name", "1");
    if let Some(version) = context.pointer("/client/clientVersion").and_then(Value::as_str) {
        request = request.header("X-YouTube-Client-Version", version);
    }
    if let Some(visitor) = context.pointer("/client/visitorData").and_then(Value::as_str) {
        request = request.header("X-Goog-Visitor-Id", visitor);
    }
    request
}

fn find_youtube_channel_id(value: &Value) -> Option<String> {
    let header_id = value.pointer("/header/c4TabbedHeaderRenderer/channelId").and_then(Value::as_str);
    let metadata_id = value.pointer("/metadata/channelMetadataRenderer/externalId").and_then(Value::as_str);
    if let Some(id) = header_id.or(metadata_id).filter(|id| id.starts_with("UC") && id.len() == 24) {
        return Some(id.to_owned());
    }
    match value {
        Value::Object(object) => {
            let candidates = [
                value.pointer("/channelMetadataRenderer/externalId").and_then(Value::as_str),
                value.pointer("/c4TabbedHeaderRenderer/channelId").and_then(Value::as_str),
                object.get("browseId").and_then(Value::as_str),
            ];
            if let Some(id) = candidates.into_iter().flatten().find(|id| id.starts_with("UC") && id.len() == 24) {
                return Some(id.to_owned());
            }
            object.values().find_map(find_youtube_channel_id)
        }
        Value::Array(array) => array.iter().find_map(find_youtube_channel_id),
        _ => None,
    }
}

fn find_youtube_video_owner_channel_id(value: &Value) -> Option<String> {
    match value {
        Value::Object(object) => {
            let details = value.pointer("/videoDetails/channelId").and_then(Value::as_str);
            let owner = value.pointer("/videoOwnerRenderer/navigationEndpoint/browseEndpoint/browseId")
                .and_then(Value::as_str);
            if let Some(id) = details.or(owner).filter(|id| id.starts_with("UC") && id.len() == 24) {
                return Some(id.to_owned());
            }
            object.values().find_map(find_youtube_video_owner_channel_id)
        }
        Value::Array(array) => array.iter().find_map(find_youtube_video_owner_channel_id),
        _ => None,
    }
}

fn find_live_video_id(value: &Value) -> Option<String> {
    match value {
        Value::Object(object) => {
            if let Some(id) = object.get("videoId").and_then(Value::as_str) {
                let live = object.get("thumbnailOverlays").and_then(Value::as_array)
                    .is_some_and(|overlays| overlays.iter().any(|overlay|
                        overlay.pointer("/thumbnailOverlayTimeStatusRenderer/style").and_then(Value::as_str) == Some("LIVE")));
                if id.len() == 11 && live { return Some(id.to_owned()); }
            }
            if object.get("contentType").and_then(Value::as_str) == Some("LOCKUP_CONTENT_TYPE_VIDEO") {
                if let Some(id) = object.get("contentId").and_then(Value::as_str) {
                    let live = value.pointer("/contentImage/thumbnailViewModel/overlays")
                        .and_then(Value::as_array).is_some_and(|overlays| overlays.iter().any(|overlay|
                            overlay.pointer("/thumbnailBottomOverlayViewModel/badges")
                                .and_then(Value::as_array).is_some_and(|badges| badges.iter().any(|badge|
                                    badge.pointer("/thumbnailBadgeViewModel/badgeStyle").and_then(Value::as_str)
                                        == Some("THUMBNAIL_OVERLAY_BADGE_STYLE_LIVE")))));
                    if id.len() == 11 && live { return Some(id.to_owned()); }
                }
            }
            object.values().find_map(find_live_video_id)
        }
        Value::Array(array) => array.iter().find_map(find_live_video_id),
        _ => None,
    }
}

fn normalize_youtube_channel(value: &str) -> Result<String, String> {
    let mut value = value.trim().trim_end_matches('/').to_owned();
    if value.starts_with("https://") || value.starts_with("http://") {
        let url = reqwest::Url::parse(&value).map_err(|e| e.to_string())?;
        value = url.path().trim_matches('/').to_owned();
        if let Some(rest) = value.strip_prefix("channel/") {
            value = format!("channel/{}", rest.split('/').next().unwrap_or_default());
        } else if let Some(index) = value.find('/') {
            value.truncate(index);
        }
    }
    if value.is_empty() { return Err("configure a YouTube channel handle or channel ID".into()); }
    if value.starts_with("channel/UC") { Ok(value) }
    else if value.starts_with("UC") { Ok(format!("channel/{value}")) }
    else if value.starts_with('@') { Ok(value) }
    else { Ok(format!("@{value}")) }
}

fn extract_embedded_json(html: &str, markers: &[&str]) -> Option<Value> {
    for marker in markers {
        let Some(start) = html.find(marker).map(|i| i + marker.len()) else { continue; };
        let tail = html[start..].trim_start();
        let Some(open) = tail.find('{') else { continue; };
        let bytes = tail.as_bytes();
        let mut depth = 0i32;
        let mut quoted = false;
        let mut escaped = false;
        for (i, byte) in bytes.iter().enumerate().skip(open) {
            let ch = *byte as char;
            if quoted {
                if escaped { escaped = false; }
                else if ch == '\\' { escaped = true; }
                else if ch == '"' { quoted = false; }
            } else if ch == '"' { quoted = true; }
            else if ch == '{' { depth += 1; }
            else if ch == '}' {
                depth -= 1;
                if depth == 0 { return serde_json::from_slice(&bytes[open..=i]).ok(); }
            }
        }
    }
    None
}

fn extract_merged_embedded_objects(html: &str, markers: &[&str]) -> Option<Value> {
    let mut merged = serde_json::Map::new();
    for marker in markers {
        let mut search_from = 0;
        while let Some(marker_at) = html[search_from..].find(marker).map(|i| i + search_from) {
            let start = marker_at + marker.len();
            let tail = html.get(start..)?.trim_start();
            let offset = html.len() - tail.len();
            let bytes = html.as_bytes();
            if bytes.get(offset) != Some(&b'{') {
                search_from = start;
                continue;
            }
            let mut depth = 0i32;
            let mut quoted = false;
            let mut escaped = false;
            let mut parsed_end = None;
            for (i, byte) in bytes.iter().enumerate().skip(offset) {
                let ch = *byte as char;
                if quoted {
                    if escaped { escaped = false; }
                    else if ch == '\\' { escaped = true; }
                    else if ch == '"' { quoted = false; }
                } else if ch == '"' { quoted = true; }
                else if ch == '{' { depth += 1; }
                else if ch == '}' {
                    depth -= 1;
                    if depth == 0 { parsed_end = Some(i + 1); break; }
                }
            }
            let Some(end) = parsed_end else { break; };
            if let Ok(Value::Object(part)) = serde_json::from_slice::<Value>(&bytes[offset..end]) {
                merged.extend(part);
            }
            search_from = end;
        }
    }
    if merged.is_empty() { None } else { Some(Value::Object(merged)) }
}

fn find_live_chat_renderer(value: &Value) -> Option<Value> {
    match value {
        Value::Object(object) => {
            if let Some(renderer) = object.get("liveChatRenderer") {
                if renderer.get("continuations").is_some() && renderer.get("isReplay").and_then(Value::as_bool) != Some(true) {
                    return Some(renderer.clone());
                }
            }
            for child in object.values() {
                if let Some(found) = find_live_chat_renderer(child) { return Some(found); }
            }
            None
        }
        Value::Array(array) => array.iter().find_map(find_live_chat_renderer),
        _ => None,
    }
}

fn find_continuation(value: &Value) -> Option<String> {
    find_continuation_with_delay(value).map(|(token, _)| token)
}

fn find_continuation_with_delay(value: &Value) -> Option<(String, Duration)> {
    match value {
        Value::Object(object) => {
            if let Some(continuations) = object.get("continuations").and_then(Value::as_array) {
                for preferred in ["reloadContinuationData", "timedContinuationData", "invalidationContinuationData"] {
                    for item in continuations {
                        if let Some(data) = item.get(preferred) {
                            if let Some(token) = data.get("continuation").and_then(Value::as_str) {
                                if !token.is_empty() {
                                    let milliseconds = data.get("timeoutMs").and_then(Value::as_u64)
                                        .or_else(|| data.get("timeUntilLastMessageMsec").and_then(Value::as_u64))
                                        .unwrap_or(3000).clamp(1000, 60000);
                                    return Some((token.to_owned(), Duration::from_millis(milliseconds)));
                                }
                            }
                        }
                    }
                }
            }
            for child in object.values() {
                if let Some(found) = find_continuation_with_delay(child) { return Some(found); }
            }
            None
        }
        Value::Array(array) => array.iter().find_map(find_continuation_with_delay),
        _ => None,
    }
}

fn collect_youtube_messages(value: &Value, out: &mut Vec<(String, String, String, String, bool, bool)>) {
    const TYPES: &[&str] = &["liveChatTextMessageRenderer", "liveChatPaidMessageRenderer",
        "liveChatMembershipItemRenderer", "liveChatPaidStickerRenderer"];
    match value {
        Value::Object(object) => {
            for kind in TYPES {
                if let Some(renderer) = object.get(*kind) {
                    let id = renderer.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
                    let author = renderer.pointer("/authorName/simpleText").and_then(Value::as_str).unwrap_or("YouTube").to_owned();
                    let body = renderer.pointer("/message/runs").and_then(Value::as_array)
                        .map(|runs| {
                            let mut text = String::new();
                            for run in runs {
                                if let Some(part) = run.get("text").and_then(Value::as_str) {
                                    text.push_str(part);
                                } else if text.is_empty() {
                                    if let Some(shortcut) = run.pointer("/emoji/shortcuts/0").and_then(Value::as_str) {
                                        text.push_str(shortcut);
                                    }
                                }
                            }
                            text
                        })
                        .filter(|s| !s.is_empty())
                        .or_else(|| renderer.pointer("/headerSubtext/simpleText").and_then(Value::as_str).map(str::to_owned))
                        .unwrap_or_default();
                    let user_id = renderer.pointer("/authorExternalChannelId").and_then(Value::as_str)
                        .unwrap_or(&author).to_owned();
                    let badges = renderer.get("authorBadges").and_then(Value::as_array);
                    let is_owner = badges.is_some_and(|badges| badges.iter().any(|badge| {
                        badge.pointer("/liveChatAuthorBadgeRenderer/tooltip").and_then(Value::as_str)
                            .is_some_and(|label| label.eq_ignore_ascii_case("owner"))
                    }));
                    let is_bot = renderer.get("isBot").and_then(Value::as_bool) == Some(true)
                        || renderer.get("is_bot").and_then(Value::as_bool) == Some(true);
                    if !id.is_empty() && !body.trim().is_empty() {
                        out.push((id, user_id, author, body, is_bot, is_owner));
                    }
                }
            }
            for child in object.values() { collect_youtube_messages(child, out); }
        }
        Value::Array(array) => for child in array { collect_youtube_messages(child, out); },
        _ => {}
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channel_urls_normalize_to_provider_slugs() {
        assert_eq!(normalize_twitch_channel("https://www.twitch.tv/ale5is14"), Some("ale5is14".into()));
        assert_eq!(normalize_kick_channel("https://kick.com/ale5is"), Some("ale5is".into()));
        assert_eq!(normalize_kick_channel("bad/name"), None);
    }

    #[test]
    fn twitch_irc_tags_produce_normalized_chat_message() {
        let line = r#"@badge-info=;badges=broadcaster/1;display-name=Ale\sS;id=evt-1;room-id=42;user-id=42 :ale!ale@ale.tmi.twitch.tv PRIVMSG #ale :hola desde Twitch"#;
        let parsed = parse_twitch_privmsg(line).unwrap();
        assert_eq!(parsed.0, "evt-1");
        assert_eq!(parsed.1, "42");
        assert_eq!(parsed.2, "Ale S");
        assert_eq!(parsed.3, "hola desde Twitch");
        assert!(!parsed.4);
        assert!(parsed.5);
    }

    #[test]
    fn twitch_explicit_bot_tag_is_preserved_for_coin_filters() {
        let line = r#"@badges=;display-name=Helper;id=evt-bot;is-bot=1;user-id=77 :helper!helper@helper.tmi.twitch.tv PRIVMSG #ale :automated message"#;
        let parsed = parse_twitch_privmsg(line).unwrap();
        assert!(parsed.4);
        assert!(!parsed.5);
    }

    #[test]
    fn twitch_ignores_non_chat_irc_frames() {
        assert!(parse_twitch_privmsg("PING :tmi.twitch.tv").is_none());
    }

    #[test]
    fn kick_chat_event_extracts_sender_and_message() {
        let data = json!({
            "id": "kick-event-9",
            "sender": {"id": 123, "username": "viewer", "is_bot": true, "is_channel_owner": false},
            "content": "hola Kick"
        });
        let parsed = parse_kick_message(&data, "{}").unwrap();
        assert_eq!(parsed.0, "kick-event-9");
        assert_eq!(parsed.1, "123");
        assert_eq!(parsed.2, "viewer");
        assert_eq!(parsed.3, "hola Kick");
        assert!(parsed.4);
        assert!(!parsed.5);
    }

    #[test]
    fn kick_channel_owner_flag_is_preserved_for_coin_filters() {
        let data = json!({
            "id": "kick-owner-event",
            "sender": {"id": 1, "username": "streamer", "is_channel_owner": true},
            "content": "owner message"
        });
        let parsed = parse_kick_message(&data, "{}").unwrap();
        assert!(!parsed.4);
        assert!(parsed.5);
    }

    #[test]
    fn youtube_renderer_extracts_text_and_author_id() {
        let value = json!({
            "liveChatTextMessageRenderer": {
                "id": "yt-event-1",
                "authorExternalChannelId": "UCviewer",
                "authorName": {"simpleText": "Viewer"},
                "authorBadges": [{"liveChatAuthorBadgeRenderer": {"tooltip": "Owner"}}],
                "message": {"runs": [{"text": "hola "}, {"text": "YouTube"}]}
            }
        });
        let mut messages = Vec::new();
        collect_youtube_messages(&value, &mut messages);
        assert_eq!(messages, vec![("yt-event-1".into(), "UCviewer".into(), "Viewer".into(), "hola YouTube".into(), false, true)]);
    }

    #[test]
    fn youtube_continuation_uses_server_poll_interval() {
        let value = json!({
            "continuations": [{
                "timedContinuationData": {
                    "continuation": "next-page",
                    "timeoutMs": 5000
                }
            }]
        });
        let (token, delay) = find_continuation_with_delay(&value).unwrap();
        assert_eq!(token, "next-page");
        assert_eq!(delay, Duration::from_secs(5));
    }
}
