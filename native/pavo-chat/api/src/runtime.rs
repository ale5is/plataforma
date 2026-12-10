use crate::{chat::{ChatMessage, MessageFeed}, commands, economy::{Economy, rewards}, settings};
use std::sync::{atomic::{AtomicBool, Ordering}, Mutex, OnceLock, RwLock};
use std::collections::{HashMap, VecDeque};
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
    pending_actions: VecDeque<PendingAction>,
    pending_redemptions: HashMap<(String, String, String), Instant>,
}


static RUNTIME: OnceLock<Mutex<Runtime>> = OnceLock::new();

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingAction {
    pub reply: String,
    pub commands: Vec<String>,
    pub platform: Option<String>,
    pub user_id: Option<String>,
    pub reward_id: Option<String>,
}
static LEDGER_PATH: OnceLock<RwLock<Option<PathBuf>>> = OnceLock::new();
#[cfg(not(test))]
static LEDGER_ACTIVE_PATH: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
#[cfg(not(test))]
static LEDGER_SWITCH_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
#[cfg(not(test))]
static LEDGER_LOAD_FAILED: AtomicBool = AtomicBool::new(false);

/// Set the client-local ledger path from Horizon's config directory.
pub fn set_ledger_path(path: PathBuf) {
    if let Ok(mut current) = LEDGER_PATH.get_or_init(|| RwLock::new(None)).write() {
        *current = Some(path);
    }
}

#[cfg(not(test))]
fn configured_ledger_path() -> PathBuf {
    LEDGER_PATH.get_or_init(|| RwLock::new(None)).read().ok().and_then(|path| path.as_ref().cloned())
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_default().join(settings::current().pavocoins.balance_file))
}

#[cfg(not(test))]
fn ensure_ledger_loaded() {
    let path = configured_ledger_path();
    let switch_lock = LEDGER_SWITCH_LOCK.get_or_init(|| Mutex::new(()));
    let Ok(_switch_guard) = switch_lock.lock() else { return; };
    let active_path = LEDGER_ACTIVE_PATH.get_or_init(|| Mutex::new(None));
    let Ok(mut active_path) = active_path.lock() else { return; };
    if active_path.as_ref() == Some(&path) {
        return;
    }

    let runtime = RUNTIME.get_or_init(|| Mutex::new(Runtime::default()));
    let Ok(mut runtime) = runtime.lock() else { return; };

    // Flush the previous profile/config target before switching to another
    // ledger filename. A failed previous load is never overwritten.
    if let Some(previous_path) = active_path.as_ref() {
        if !LEDGER_LOAD_FAILED.load(Ordering::Acquire) {
            if let Err(error) = runtime.economy.save_atomic(previous_path) {
                log::warn!("Pavo Chat: could not flush previous PavoCoins ledger before changing files: {error}");
            }
        }
    }

    LEDGER_LOAD_FAILED.store(false, Ordering::Release);
    if path.exists() {
        match Economy::load(&path) {
            Ok(economy) => runtime.economy = economy,
            Err(error) => {
                LEDGER_LOAD_FAILED.store(true, Ordering::Release);
                log::warn!("Pavo Chat: could not load PavoCoins ledger; refusing to overwrite it: {error}");
            }
        }
    } else {
        runtime.economy = Economy::default();
    }
    runtime.pending_redemptions.clear();
    runtime.pending_actions.retain(|action| action.reward_id.is_none());
    *active_path = Some(path);
}

#[cfg(not(test))]
fn ledger_available() -> bool {
    !LEDGER_LOAD_FAILED.load(Ordering::Acquire)
}

#[cfg(not(test))]
fn persist_ledger(runtime: &Runtime) -> Result<(), String> {
    if LEDGER_LOAD_FAILED.load(Ordering::Acquire) {
        return Err("the configured PavoCoins ledger is unavailable; the existing file was left untouched".into());
    }
    let path = configured_ledger_path();
    runtime.economy.save_atomic(&path)
}

// Unit tests must not read or write a developer's real PavoCoins file.
#[cfg(test)]
fn ensure_ledger_loaded() {}

#[cfg(test)]
fn ledger_available() -> bool { true }

#[cfg(test)]
fn persist_ledger(_runtime: &Runtime) -> Result<(), String> { Ok(()) }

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
        && ledger_available()
        && !(config.pavocoins.ignore_bots && (
            message.is_bot || config.pavocoins.matches_bot(&message.user_id, &message.display_name)
        ))
        && !(config.pavocoins.ignore_owner && message.is_owner)
    {
        let previous_economy = runtime.economy.clone();
        let awarded = runtime.economy.award(
            &message.platform,
            &message.user_id,
            &message.display_name,
            config.pavocoins.points_per_interval,
            std::time::Duration::from_secs(config.pavocoins.award_interval_minutes.saturating_mul(60)),
            now,
        );
        if awarded > 0 {
            if let Err(error) = persist_ledger(&runtime) {
                runtime.economy = previous_economy;
                log::warn!("Pavo Chat: PavoCoins award was rolled back because the ledger could not be saved: {error}");
            }
        }
    }

    let mut words = message.body.split_whitespace();
    let Some(command) = words.next() else { return IngestResult::MessageAccepted; };
    let result = match command.to_ascii_lowercase().as_str() {
        "!coins" | "!shop" | "!redeem" if config.pavocoins.enabled && !ledger_available() => {
            IngestResult::Reply("PavoCoins no está disponible: no se pudo cargar o guardar el archivo de saldos. El archivo existente se conserva sin sobrescribir.".into())
        }
        "!coins" if config.pavocoins.enabled && ledger_available() => {
            let balance = runtime.economy.balance(&message.platform, &message.user_id);
            IngestResult::Reply(format!("{} de {}: {}", config.pavocoins.display_name, message.display_name, balance))
        }
        "!shop" if config.pavocoins.enabled && ledger_available() => {
            let catalogue = rewards();
            if catalogue.is_empty() {
                IngestResult::Reply("La tienda no tiene recompensas configuradas.".into())
            } else {
                let entries = catalogue.iter().map(|r| format!("{}: {} ({} {})", r.id, r.name, r.cost, config.pavocoins.display_name)).collect::<Vec<_>>().join(" | ");
                IngestResult::Reply(entries)
            }
        }
        "!redeem" if config.pavocoins.enabled && ledger_available() => {
            let id = words.next();
            if id.is_none() || words.next().is_some() {
                IngestResult::Reply("Uso: !redeem <id>".into())
            } else if let Some(reward) = rewards().into_iter().find(|reward| Some(reward.id.as_str()) == id) {
                runtime.pending_redemptions.retain(|_, created| now.saturating_duration_since(*created) < std::time::Duration::from_secs(120));
                let pending_key = (message.platform.clone(), message.user_id.clone(), reward.id.clone());
                if !runtime.pending_redemptions.is_empty() {
                    IngestResult::Reply("Hay un canje pendiente de confirmación. El streamer debe usar /pavochat confirm o /pavochat cancel.".into())
                } else if runtime.pending_redemptions.contains_key(&pending_key) {
                    IngestResult::Reply("Ese canje todavía se está procesando.".into())
                } else {
                    match runtime.economy.prepare_redeem(&message.platform, &message.user_id, &reward, if streamer_player.is_empty() { "@s" } else { streamer_player }, now) {
                        Ok(commands) => {
                            runtime.pending_redemptions.insert(pending_key, now);
                            IngestResult::Redeem { reply: format!("{} solicitó {}.", message.display_name, reward.name), commands }
                        },
                        Err("not enough points") => IngestResult::Reply(format!("No tienes suficientes {}.", config.pavocoins.display_name)),
                        Err("redemption cooldown") => IngestResult::Reply("Espera antes de volver a canjear.".into()),
                        Err(_) => IngestResult::Reply("No se pudo completar el canje.".into()),
                    }
                }
            } else {
                IngestResult::Reply("Recompensa no encontrada.".into())
            }
        }
        _ => IngestResult::MessageAccepted,
    };
    match &result {
        IngestResult::Reply(reply) => runtime.pending_actions.push_back(PendingAction {
            reply: reply.clone(), commands: Vec::new(), platform: None, user_id: None, reward_id: None,
        }),
        IngestResult::Redeem { reply, commands } => runtime.pending_actions.push_back(PendingAction {
            reply: reply.clone(), commands: commands.clone(), platform: Some(message.platform.clone()),
            user_id: Some(message.user_id.clone()),
            reward_id: message.body.split_whitespace().nth(1).map(str::to_owned),
        }),
        _ => {}
    }
    while runtime.pending_actions.len() > 100 {
        if let Some(dropped) = runtime.pending_actions.pop_front() {
            if let (Some(platform), Some(user_id), Some(reward_id)) =
                (dropped.platform, dropped.user_id, dropped.reward_id) {
                runtime.pending_redemptions.remove(&(platform, user_id, reward_id));
            }
        }
    }
    result
}

/// Commit a reserved reward after the host has executed every command successfully.
pub fn complete_redemption(platform: &str, user_id: &str, reward_id: &str) -> Result<(), String> {
    ensure_ledger_loaded();
    let reward = rewards().into_iter().find(|reward| reward.id == reward_id)
        .ok_or_else(|| "reward not found".to_owned())?;
    let runtime = RUNTIME.get_or_init(|| Mutex::new(Runtime::default()));
    let mut runtime = runtime.lock().map_err(|_| "Pavo Chat runtime lock poisoned".to_owned())?;
    let key = (platform.to_ascii_lowercase(), user_id.to_owned(), reward.id.clone());
    let prepared_at = runtime.pending_redemptions.get(&key).copied()
        .ok_or_else(|| "redemption is not pending".to_owned())?;
    let now = Instant::now();
    if now.saturating_duration_since(prepared_at) > std::time::Duration::from_secs(120) {
        runtime.pending_redemptions.remove(&key);
        return Err("redemption reservation expired".into());
    }
    let previous_economy = runtime.economy.clone();
    runtime.economy.commit_redeem(platform, user_id, &reward, now)
        .map_err(|error| error.to_owned())?;
    if let Err(error) = persist_ledger(&runtime) {
        runtime.economy = previous_economy;
        return Err(format!("could not persist redemption; charge was rolled back: {error}"));
    }
    runtime.pending_redemptions.remove(&key);
    Ok(())
}

/// The streamer manually confirms the single pending reward after checking the
/// server actually executed the complete command sequence. Sending chat alone is
/// not treated as proof of server execution.
pub fn confirm_pending_redemption() -> Result<String, String> {
    ensure_ledger_loaded();
    if !ledger_available() {
        return Err("PavoCoins no está disponible porque el archivo de saldos no pudo cargarse.".into());
    }
    let runtime = RUNTIME.get_or_init(|| Mutex::new(Runtime::default()));
    let mut runtime = runtime.lock().map_err(|_| "Pavo Chat runtime lock poisoned".to_owned())?;
    if runtime.pending_redemptions.len() != 1 {
        return Err(if runtime.pending_redemptions.is_empty() {
            "No hay ningún canje pendiente.".into()
        } else {
            "Hay varios canjes pendientes; no se confirmó ninguno por seguridad.".into()
        });
    }
    let (key, prepared_at) = runtime.pending_redemptions.iter().next()
        .map(|(key, at)| (key.clone(), *at))
        .ok_or_else(|| "No hay ningún canje pendiente.".to_owned())?;
    let now = Instant::now();
    if now.saturating_duration_since(prepared_at) > std::time::Duration::from_secs(120) {
        runtime.pending_redemptions.remove(&key);
        return Err("El canje expiró; no se descontaron puntos.".into());
    }
    let Some(reward) = rewards().into_iter().find(|reward| reward.id == key.2) else {
        runtime.pending_redemptions.remove(&key);
        return Err("La recompensa ya no existe; no se descontaron puntos.".into());
    };
    let previous_economy = runtime.economy.clone();
    if let Err(error) = runtime.economy.commit_redeem(&key.0, &key.1, &reward, now) {
        runtime.pending_redemptions.remove(&key);
        return Err(error.to_owned());
    }
    if let Err(error) = persist_ledger(&runtime) {
        runtime.economy = previous_economy;
        return Err(format!("No se pudo guardar el saldo; no se descontaron puntos y el canje sigue pendiente: {error}"));
    }
    runtime.pending_redemptions.remove(&key);
    Ok(format!("Canje de {} confirmado. Se descontaron {} puntos.", reward.name, reward.cost))
}

/// The streamer cancels the single pending reward without charging points.
pub fn cancel_pending_redemption() -> Result<String, String> {
    let runtime = RUNTIME.get_or_init(|| Mutex::new(Runtime::default()));
    let mut runtime = runtime.lock().map_err(|_| "Pavo Chat runtime lock poisoned".to_owned())?;
    if runtime.pending_redemptions.len() != 1 {
        return Err(if runtime.pending_redemptions.is_empty() {
            "No hay ningún canje pendiente.".into()
        } else {
            "Hay varios canjes pendientes; no se canceló ninguno.".into()
        });
    }
    let key = runtime.pending_redemptions.keys().next().cloned()
        .ok_or_else(|| "No hay ningún canje pendiente.".to_owned())?;
    runtime.pending_redemptions.remove(&key);
    Ok(format!("Canje {} cancelado. No se descontaron puntos.", key.2))
}

/// Cancel a reserved reward when command execution fails; no points were deducted.
pub fn cancel_redemption(platform: &str, user_id: &str, reward_id: &str) {
    if let Some(runtime) = RUNTIME.get() {
        if let Ok(mut runtime) = runtime.lock() {
            runtime.pending_redemptions.remove(&(
                platform.to_ascii_lowercase(),
                user_id.to_owned(),
                reward_id.to_owned(),
            ));
        }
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

/// Load the existing snapshot before the final shutdown write, and never replace a corrupt ledger.
#[cfg(not(test))]
pub fn flush_ledger() -> Result<(), String> {
    ensure_ledger_loaded();
    if LEDGER_LOAD_FAILED.load(Ordering::Acquire) {
        return Err("the existing PavoCoins ledger could not be loaded; it was left untouched".into());
    }
    save_ledger(&configured_ledger_path())
}

#[cfg(test)]
pub fn flush_ledger() -> Result<(), String> { Ok(()) }

/// Drain provider replies and reward actions on the client render thread.
pub fn drain_actions() -> Vec<PendingAction> {
    ensure_ledger_loaded();
    let Ok(mut runtime) = RUNTIME.get_or_init(|| Mutex::new(Runtime::default())).lock() else {
        return Vec::new();
    };
    if !commands::enabled() || !settings::current().chat.enabled {
        runtime.pending_actions.clear();
        runtime.pending_redemptions.clear();
        return Vec::new();
    }
    runtime.pending_actions.drain(..).collect()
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
        let balance_before_dispatch = RUNTIME.get().unwrap().lock().unwrap().economy.balance("twitch", "viewer-coin-test");
        assert_eq!(balance_before_dispatch, 1000, "preparing a reward must not charge the viewer");
        cancel_redemption("twitch", "viewer-coin-test", "diamond");
        assert!(matches!(ingest(message("runtime-7", "viewer-coin-test", "!redeem diamond"), "Streamer", now), IngestResult::Redeem { .. }));
        assert!(confirm_pending_redemption().unwrap().contains("confirmado"));
        let balance_after_dispatch = RUNTIME.get().unwrap().lock().unwrap().economy.balance("twitch", "viewer-coin-test");
        assert_eq!(balance_after_dispatch, 900, "charge only after the host confirms command execution");
    }
}
