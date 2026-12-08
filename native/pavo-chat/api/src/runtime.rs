use crate::{chat::{ChatMessage, MessageFeed}, commands, economy::{Economy, rewards}, settings};
use std::sync::{Mutex, OnceLock};
use std::collections::VecDeque;
use std::{path::{Path, PathBuf}, time::Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IngestResult {
    Disabled,
    ProviderDisabled,
    DuplicateOrInvalid,
    MessageAccepted,
    Reply(String),
    Redeem { reply: String, commands: Vec<String> },
}

#[derive(Default)]
struct Runtime {
    feed: MessageFeed,
    economy: Economy,
    pending_chat: VecDeque<ChatMessage>,
}


static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();
static LEDGER_INITIALIZED: OnceLock<()> = OnceLock::new();

fn configured_ledger_path() -> PathBuf {
    let file = settings::current().pavocoins.balance_file;
    std::env::current_dir().unwrap_or_default().join(file)
}

fn ensure_ledger_loaded() {
    LEDGER_INITIALIZED.get_or_init(|| {
        let path = configured_ledger_path();
        if path.exists() {
            if let Err(error) = load_ledger(&path) {
                log::warn!("Pavo Chat: could not load PavoCoins ledger: {error}");
            }
        }
    });
}

fn persist_ledger(runtime: &Runtime) {
    let path = configured_ledger_path();
    if let Err(error) = runtime.economy.save_atomic(&path) {
        log::warn!("Pavo Chat: could not save PavoCoins ledger: {error}");
    }
}

/// Accept one normalized provider message. The provider adapter must authenticate
/// the source and supply the provider's stable user ID and unique event ID.
pub fn ingest(message: ChatMessage, streamer_player: &str, now: Instant) -> IngestResult {
    if !commands::enabled() { return IngestResult::Disabled; }
    let config = settings::current();
    if !config.chat.enabled { return IngestResult::Disabled; }
    ensure_ledger_loaded();

    let provider = match message.platform.as_str() {
        "twitch" => &config.twitch,
        "kick" => &config.kick,
        "youtube" => &config.youtube,
        _ => return IngestResult::ProviderDisabled,
    };
    if !provider.enabled { return IngestResult::ProviderDisabled; }

    let runtime = RUNTIME.get_or_init(|| Mutex::new(Runtime::default()));
    let Ok(mut runtime) = runtime.lock() else { return IngestResult::DuplicateOrInvalid; };
    runtime.feed.set_capacity(config.chat.max_visible_messages);
    if !runtime.feed.push(message.clone()) {
        return IngestResult::DuplicateOrInvalid;
    }
    // Queue only a bounded number of not-yet-inserted messages. The client
    // chat hook drains this on the render thread into Horizon's real Chat.
    runtime.pending_chat.push_back(message.clone());
    while runtime.pending_chat.len() > config.chat.max_visible_messages.clamp(1, 100) {
        runtime.pending_chat.pop_front();
    }

    if config.pavocoins.enabled
        && !(config.pavocoins.ignore_bots && message.is_bot)
        && !(config.pavocoins.ignore_owner && message.is_owner)
    {
        let awarded = runtime.economy.award(
            &message.platform,
            &message.user_id,
            &message.display_name,
            config.pavocoins.points_per_interval,
            std::time::Duration::from_secs(config.pavocoins.award_interval_minutes.saturating_mul(60)),
            now,
        );
        if awarded > 0 {
            persist_ledger(&runtime);
        }
    }

    let mut words = message.body.split_whitespace();
    let Some(command) = words.next() else { return IngestResult::MessageAccepted; };
    match command.to_ascii_lowercase().as_str() {
        "!coins" if config.pavocoins.enabled => {
            let balance = runtime.economy.balance(&message.platform, &message.user_id);
            IngestResult::Reply(format!("{} de {}: {}", config.pavocoins.display_name, message.display_name, balance))
        }
        "!shop" if config.pavocoins.enabled => {
            let catalogue = rewards();
            if catalogue.is_empty() {
                IngestResult::Reply("La tienda no tiene recompensas configuradas.".into())
            } else {
                let entries = catalogue.iter().map(|r| format!("{}: {} ({} {})", r.id, r.name, r.cost, config.pavocoins.display_name)).collect::<Vec<_>>().join(" | ");
                IngestResult::Reply(entries)
            }
        }
        "!redeem" if config.pavocoins.enabled => {
            let Some(id) = words.next() else {
                return IngestResult::Reply("Uso: !redeem <id>".into());
            };
            if words.next().is_some() {
                return IngestResult::Reply("Uso: !redeem <id>".into());
            }
            let Some(reward) = rewards().into_iter().find(|reward| reward.id == id) else {
                return IngestResult::Reply("Recompensa no encontrada.".into());
            };
            match runtime.economy.redeem(&message.platform, &message.user_id, &reward, streamer_player, now) {
                Ok(commands) => {
                    // Save the deduction before exposing commands to the host.
                    persist_ledger(&runtime);
                    IngestResult::Redeem {
                        reply: format!("{} canjeó {}.", message.display_name, reward.name),
                        commands,
                    }
                },
                Err("not enough points") => IngestResult::Reply(format!("No tienes suficientes {}.", config.pavocoins.display_name)),
                Err("redemption cooldown") => IngestResult::Reply("Espera antes de volver a canjear.".into()),
                Err(_) => IngestResult::Reply("No se pudo completar el canje.".into()),
            }
        }
        _ => IngestResult::MessageAccepted,
    }
}

/// Restore PavoCoins from the configured local ledger path.
pub fn load_ledger(path: &Path) -> Result<(), String> {
    let economy = Economy::load(path)?;
    let runtime = RUNTIME.get_or_init(|| Mutex::new(Runtime::default()));
    let mut runtime = runtime.lock().map_err(|_| "Pavo Chat runtime lock poisoned".to_owned())?;
    runtime.economy = economy;
    Ok(())
}

/// Persist the current PavoCoins balances to the configured local ledger path.
/// The game host should call this after awards/redemptions and on orderly shutdown.
pub fn save_ledger(path: &Path) -> Result<(), String> {
    let runtime = RUNTIME.get_or_init(|| Mutex::new(Runtime::default()));
    let runtime = runtime.lock().map_err(|_| "Pavo Chat runtime lock poisoned".to_owned())?;
    runtime.economy.save_atomic(path)
}

/// Drain provider messages for insertion into Horizon's normal chat history.
/// Called only from the client render hook, so Chat and its font atlas stay on
/// the game's render thread.
pub fn drain_chat_messages() -> Vec<ChatMessage> {
    let config = settings::current();
    if !commands::enabled() || !config.chat.enabled {
        return Vec::new();
    }
    let Ok(mut runtime) = RUNTIME.get_or_init(|| Mutex::new(Runtime::default())).lock() else {
        return Vec::new();
    };
    runtime.pending_chat.drain(..).filter(|message| match message.platform.as_str() {
        "twitch" => config.chat.show_twitch,
        "kick" => config.chat.show_kick,
        "youtube" => config.chat.show_youtube,
        _ => false,
    }).collect()
}

/// Snapshot for diagnostics and integrations. Messages are newest-last.
pub fn visible_messages() -> Vec<ChatMessage> {
    let config = settings::current();
    if !commands::enabled() || !config.chat.enabled { return Vec::new(); }
    RUNTIME.get_or_init(|| Mutex::new(Runtime::default()))
        .lock().map(|runtime| runtime.feed.messages().filter(|message| match message.platform.as_str() {
            "twitch" => config.chat.show_twitch,
            "kick" => config.chat.show_kick,
            "youtube" => config.chat.show_youtube,
            _ => false,
        }).cloned().collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{replace, Settings};

    fn message(id: &str, user_id: &str, body: &str) -> ChatMessage {
        ChatMessage {
            platform: "twitch".into(), event_id: id.into(), user_id: user_id.into(),
            display_name: "Viewer".into(), body: body.into(), is_bot: false, is_owner: false,
        }
    }

    #[test]
    fn ingest_filters_disabled_provider_and_deduplicates_events() {
        let mut config = Settings::default();
        config.twitch.enabled = true;
        config.chat.enabled = true;
        replace(config);
        commands::handle("pavochat on");
        assert_eq!(ingest(message("runtime-1", "viewer-feed-test", "hello"), "Streamer", Instant::now()), IngestResult::MessageAccepted);
        assert_eq!(ingest(message("runtime-1", "viewer-feed-test", "hello again"), "Streamer", Instant::now()), IngestResult::DuplicateOrInvalid);
        let mut config = Settings::default();
        config.twitch.enabled = false;
        replace(config);
        assert_eq!(ingest(message("runtime-2", "viewer-feed-test", "hello"), "Streamer", Instant::now()), IngestResult::ProviderDisabled);
    }

    #[test]
    fn accepted_provider_messages_are_drained_once_for_the_real_chat() {
        let mut config = Settings::default();
        config.chat.enabled = true;
        config.chat.show_twitch = true;
        config.twitch.enabled = true;
        replace(config);
        commands::handle("pavochat on");
        let unique = format!("chat-drain-{}", std::process::id());
        let _ = ingest(message("runtime-drain-1", &unique, "hello from stream"), "Streamer", Instant::now());
        let drained = drain_chat_messages();
        assert!(drained.iter().any(|m| m.user_id == unique && m.body == "hello from stream"));
        assert!(!drain_chat_messages().iter().any(|m| m.user_id == unique));
    }

    #[test]
    fn viewer_commands_return_shop_balance_and_allowlisted_redemption() {
        let mut config = Settings::default();
        config.twitch.enabled = true;
        config.pavocoins.points_per_interval = 1000;
        replace(config);
        let now = Instant::now();
        let _ = ingest(message("runtime-3", "viewer-coin-test", "hello"), "Streamer", now);
        assert!(matches!(ingest(message("runtime-4", "viewer-coin-test", "!coins"), "Streamer", now), IngestResult::Reply(text) if text.contains("1000")));
        assert!(matches!(ingest(message("runtime-5", "viewer-coin-test", "!shop"), "Streamer", now), IngestResult::Reply(text) if text.contains("diamond")));
        assert!(matches!(ingest(message("runtime-6", "viewer-coin-test", "!redeem diamond"), "Streamer", now), IngestResult::Redeem { commands, .. } if commands[0].contains("Streamer")));
    }
}
