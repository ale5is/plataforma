//! Pavo Chat native mod foundation.
//! Provider transports and in-game rendering are deliberately separate from
//! the economy core so they can be tested without opening a game connection.

pub mod chat;
mod providers;
mod commands;
mod economy;
mod settings;
pub mod runtime;

use horizon_client::mod_api::{
    CommandEvent, CommandsEvent, ConfigLoadingEvent, ConfigReloadingEvent, Flow, Hooks, Host,
    GuiLayerPostEvent, NativeConfig, NativeConfigKind, RegisterConfigsEvent, Text,
};

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(PavoChat)
}

struct PavoChat;

impl Hooks for PavoChat {
    fn commands(&self, _host: &mut dyn Host, event: &mut CommandsEvent<'_>) {
        event.commands.push("pavochat");
    }

    fn command(&self, host: &mut dyn Host, event: &mut CommandEvent<'_>) -> Flow {
        if let Some(message) = handle_redemption_control(&event.command) {
            host.client_action_bar(Text::literal(message), false);
            Flow::Cancel
        } else if let Some(message) = commands::handle(&event.command) {
            host.client_action_bar(Text::literal(message), false);
            Flow::Cancel
        } else {
            Flow::Continue
        }
    }

    fn gui_layer_post(&self, host: &mut dyn Host, _event: &mut GuiLayerPostEvent<'_>) {
        providers::start_once();
        let config = settings::current();
        for message in runtime::drain_chat_messages() {
            let platform = if config.chat.show_platform_badge {
                match message.platform.as_str() {
                    "twitch" => "[Twitch] ",
                    "kick" => "[Kick] ",
                    "youtube" => "[YouTube] ",
                    _ => "",
                }
            } else {
                ""
            };
            let line = format!("{platform}{}: {}", message.display_name, message.body);
            host.client_chat_line(Text::literal(line));
        }
        for action in runtime::drain_actions() {
            host.client_chat_line(Text::literal(format!("[PavoCoins] {}", action.reply)));
            if action.commands.is_empty() { continue; }
            let mut sent_all = true;
            for command in &action.commands {
                if host.send_chat(&format!("/{command}")).is_err() {
                    sent_all = false;
                    break;
                }
            }
            if let (Some(platform), Some(user_id), Some(reward_id)) =
                (action.platform.as_deref(), action.user_id.as_deref(), action.reward_id.as_deref()) {
                if sent_all {
                    host.client_chat_line(Text::literal(
                        "[PavoCoins] Comandos enviados. Verifica que el servidor los ejecutó y usa /pavochat confirm para descontar los puntos, o /pavochat cancel para anular el canje."
                    ));
                } else {
                    runtime::cancel_redemption(platform, user_id, reward_id);
                    host.client_chat_line(Text::literal(
                        "[PavoCoins] Falló el envío completo. Revisa si algún comando llegó parcialmente; no se descontaron puntos."
                    ));
                }
            }
        }
    }

    fn register_configs(&self, _host: &mut dyn Host, event: &mut RegisterConfigsEvent<'_>) {
        event.configs.push(NativeConfig::new(
            "pavo_chat",
            NativeConfigKind::Client,
            settings::DEFAULT_CONFIG,
        ));
        event.configs.push(
            NativeConfig::new("pavo_chat", NativeConfigKind::Client, economy::DEFAULT_REWARDS)
                .file("pavo-chat/pavocoins-rewards.txt"),
        );
    }

    fn config_loading(&self, _host: &mut dyn Host, event: &mut ConfigLoadingEvent<'_>) {
        let config = event.config;
        if config.mod_id != "pavo_chat" {
            return;
        }
        if config.file == "pavo-chat/pavocoins-rewards.txt" {
            economy::replace_rewards(economy::Reward::parse_catalogue(&config.text));
            log::info!("Pavo Chat: loaded PavoCoins reward catalogue");
            return;
        }
        match settings::Settings::parse(&config.text) {
            Ok(settings) => {
                settings::replace(settings);
                log::info!("Pavo Chat: loaded client configuration");
            }
            Err(error) => {
                log::warn!("Pavo Chat: invalid config; keeping previous settings: {error}");
            }
        }
    }

    fn config_reloading(&self, _host: &mut dyn Host, event: &mut ConfigReloadingEvent<'_>) {
        let config = event.config;
        if config.mod_id != "pavo_chat" {
            return;
        }
        if config.file == "pavo-chat/pavocoins-rewards.txt" {
            economy::replace_rewards(economy::Reward::parse_catalogue(&config.text));
            log::info!("Pavo Chat: reloaded PavoCoins reward catalogue");
            return;
        }
        match settings::Settings::parse(&config.text) {
            Ok(settings) => {
                settings::replace(settings);
                log::info!("Pavo Chat: reloaded client configuration");
            }
            Err(error) => {
                log::warn!("Pavo Chat: invalid config reload; keeping previous settings: {error}");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::economy::{Economy, Reward};
    use std::time::{Duration, Instant};

    #[test]
    fn rewards_once_per_user_per_interval_and_tracks_platform_identity() {
        let mut economy = Economy::default();
        let now = Instant::now();
        assert_eq!(economy.award("twitch", "42", "ale", 5, Duration::from_secs(300), now), 5);
        assert_eq!(economy.award("twitch", "42", "ale", 5, Duration::from_secs(300), now + Duration::from_secs(2)), 0);
        assert_eq!(economy.award("kick", "42", "ale", 5, Duration::from_secs(300), now + Duration::from_secs(2)), 5);
        assert_eq!(economy.balance("twitch", "42"), 5);
        assert_eq!(economy.balance("kick", "42"), 5);
        assert_eq!(economy.award("twitch", "42", "ale", 5, Duration::from_secs(300), now + Duration::from_secs(301)), 5);
    }

    #[test]
    fn redemption_checks_cost_and_deducts_exactly_once() {
        let mut economy = Economy::default();
        let now = Instant::now();
        economy.award("youtube", "user-1", "Viewer", 100, Duration::ZERO, now);
        let reward = Reward { id: "diamond".into(), name: "Diamond".into(), cost: 60, commands: vec!["give {player} minecraft:diamond 1".into()] };
        assert!(economy.redeem("youtube", "user-1", &reward, "Streamer", now).is_ok());
        assert_eq!(economy.balance("youtube", "user-1"), 40);
        assert!(economy.redeem("youtube", "user-1", &reward, "Streamer", now).is_err());
        assert_eq!(economy.balance("youtube", "user-1"), 40);
    }

    #[test]
    fn reward_commands_reject_untrusted_command_syntax() {
        let good = Reward { id: "diamond".into(), name: "Diamond".into(), cost: 10, commands: vec!["give {player} minecraft:diamond 1".into()] };
        assert!(good.validate().is_ok());
        let bad = Reward { commands: vec!["say hello; op {player}".into()], ..good };
        assert!(bad.validate().is_err());
    }
    #[test]
    fn one_reward_parses_into_an_ordered_command_sequence() {
        let catalogue = "troll|Combo troll|500|effect give {player} minecraft:slowness 10 2 true ;; playsound minecraft:entity.creeper.primed master {player} ~ ~ ~ 1 1";
        let rewards = Reward::parse_catalogue(catalogue);
        assert_eq!(rewards.len(), 1);
        assert_eq!(rewards[0].commands.len(), 2);
        let mut economy = Economy::default();
        let now = Instant::now();
        economy.award("twitch", "viewer-7", "viewer", 500, Duration::ZERO, now);
        let executed = economy.redeem("twitch", "viewer-7", &rewards[0], "Streamer", now).unwrap();
        assert_eq!(executed.len(), 2);
        assert!(executed[0].contains("Streamer"));
        assert!(executed[1].contains("Streamer"));
    }

    #[test]
    fn catalogue_rejects_duplicate_ids_and_unknown_placeholders() {
        let catalogue = "one|First|10|give {player} minecraft:stone 1\none|Duplicate|20|give {player} minecraft:dirt 1\nbad|Bad|10|say {viewer} hello";
        let rewards = Reward::parse_catalogue(catalogue);
        assert_eq!(rewards.len(), 1);
        assert_eq!(rewards[0].id, "one");
    }

    #[test]
    fn ledger_round_trips_provider_ids_without_delimiter_collisions() {
        let unique = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("pavo-chat-ledger-{}-{unique}.json", std::process::id()));
        let mut economy = Economy::default();
        let now = Instant::now();
        economy.award("twitch", "user:with:colon", "Viewer", 75, Duration::ZERO, now);
        economy.award("kick", "user:with:colon", "Viewer", 25, Duration::ZERO, now);
        economy.save_atomic(&path).unwrap();
        // A second snapshot must replace the existing file (notably on Windows).
        economy.award("twitch", "user:with:colon", "Viewer", 25, Duration::ZERO, now + Duration::from_secs(1));
        economy.save_atomic(&path).unwrap();

        let loaded = Economy::load(&path).unwrap();
        assert_eq!(loaded.balance("twitch", "user:with:colon"), 100);
        assert_eq!(loaded.balance("kick", "user:with:colon"), 25);
        std::fs::remove_file(&path).unwrap();
    }
}


fn handle_redemption_control(input: &str) -> Option<String> {
    let mut parts = input.split_whitespace();
    if parts.next() != Some("pavochat") {
        return None;
    }
    match parts.next() {
        Some("confirm") => {
            if parts.next().is_some() {
                return Some("Uso: /pavochat confirm".into());
            }
            Some(runtime::confirm_pending_redemption()
                .unwrap_or_else(|error| format!("PavoCoins: {error}")))
        }
        Some("cancel") => {
            if parts.next().is_some() {
                return Some("Uso: /pavochat cancel".into());
            }
            Some(runtime::cancel_pending_redemption()
                .unwrap_or_else(|error| format!("PavoCoins: {error}")))
        }
        _ => None,
    }
}
