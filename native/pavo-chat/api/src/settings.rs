use serde::Deserialize;
use std::sync::{OnceLock, RwLock};

pub const DEFAULT_CONFIG: &str = r##"
[chat]
enabled = true
show_twitch = true
show_kick = true
show_youtube = true
show_platform_badge = true
max_visible_messages = 8
message_format = "{platform} {name}: {message}"

[twitch]
enabled = true
channel = "ale5is14"
display_name = "Twitch"
color = "#9147FF"

[kick]
enabled = true
channel = "ale5is"
display_name = "Kick"
color = "#53FC18"

[youtube]
enabled = true
channel = "@ale5is"
display_name = "YouTube"
color = "#FF3333"

[pavocoins]
enabled = true
display_name = "PavoCoins"
award_interval_minutes = 5
points_per_interval = 10
ignore_bots = true
ignore_owner = false
balance_file = "pavocoins-balances.json"
bot_usernames = ["nightbot", "streamelements", "moobot", "fossabot", "streamlabs", "wizebot", "botrix", "sery_bot"]
"##;

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub chat: ChatSettings,
    pub twitch: ProviderSettings,
    pub kick: ProviderSettings,
    pub youtube: ProviderSettings,
    pub pavocoins: CoinsSettings,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct ChatSettings {
    pub enabled: bool,
    pub show_twitch: bool,
    pub show_kick: bool,
    pub show_youtube: bool,
    pub show_platform_badge: bool,
    pub max_visible_messages: usize,
    pub message_format: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct ProviderSettings {
    pub enabled: bool,
    pub channel: String,
    pub display_name: String,
    pub color: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct CoinsSettings {
    pub enabled: bool,
    pub display_name: String,
    pub award_interval_minutes: u64,
    pub points_per_interval: u64,
    pub ignore_bots: bool,
    pub ignore_owner: bool,
    pub balance_file: String,
    pub bot_usernames: Vec<String>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            chat: ChatSettings::default(),
            twitch: ProviderSettings { enabled: true, channel: "ale5is14".into(), display_name: "Twitch".into(), color: "#9147FF".into() },
            kick: ProviderSettings { enabled: true, channel: "ale5is".into(), display_name: "Kick".into(), color: "#53FC18".into() },
            youtube: ProviderSettings { enabled: true, channel: "@ale5is".into(), display_name: "YouTube".into(), color: "#FF3333".into() },
            pavocoins: CoinsSettings::default(),
        }
    }
}
impl Default for ChatSettings {
    fn default() -> Self { Self { enabled: true, show_twitch: true, show_kick: true, show_youtube: true, show_platform_badge: true, max_visible_messages: 8, message_format: "{platform} {name}: {message}".into() } }
}
impl Default for ProviderSettings {
    fn default() -> Self { Self { enabled: false, channel: String::new(), display_name: String::new(), color: "#FFFFFF".into() } }
}
impl Default for CoinsSettings {
    fn default() -> Self { Self { enabled: true, display_name: "PavoCoins".into(), award_interval_minutes: 5, points_per_interval: 10, ignore_bots: true, ignore_owner: false, balance_file: "pavocoins-balances.json".into(), bot_usernames: vec!["nightbot".into(), "streamelements".into(), "moobot".into(), "fossabot".into(), "streamlabs".into(), "wizebot".into(), "botrix".into(), "sery_bot".into()] } }
}

impl CoinsSettings {
    pub fn matches_bot(&self, user_id: &str, display_name: &str) -> bool {
        self.bot_usernames.iter().any(|bot| {
            bot.eq_ignore_ascii_case(user_id) || bot.eq_ignore_ascii_case(display_name)
        })
    }
}

impl Settings {
    pub fn parse(input: &str) -> Result<Self, toml::de::Error> {
        let parsed: Self = toml::from_str(input)?;
        Ok(parsed.sanitized())
    }

    fn sanitized(mut self) -> Self {
        self.chat.max_visible_messages = self.chat.max_visible_messages.clamp(1, 20);
        self.pavocoins.award_interval_minutes = self.pavocoins.award_interval_minutes.clamp(1, 1440);
        self.pavocoins.points_per_interval = self.pavocoins.points_per_interval.clamp(1, 1_000_000);
        self.pavocoins.display_name = self.pavocoins.display_name.trim().chars().take(24).collect();
        if self.pavocoins.display_name.is_empty() { self.pavocoins.display_name = "PavoCoins".into(); }
        self.chat.message_format = self.chat.message_format.chars().take(100).collect();
        if !self.chat.message_format.contains("{message}") { self.chat.message_format = "{platform} {name}: {message}".into(); }
        let balance_file = std::path::Path::new(&self.pavocoins.balance_file);
        if balance_file.is_absolute() || balance_file.components().count() != 1
            || balance_file.file_name().is_none()
            || self.pavocoins.balance_file.chars().any(char::is_control)
        {
            self.pavocoins.balance_file = "pavocoins-balances.json".into();
        } else {
            self.pavocoins.balance_file = self.pavocoins.balance_file.chars().take(128).collect();
        }
        self.pavocoins.bot_usernames = self.pavocoins.bot_usernames.into_iter()
            .filter_map(|name| {
                let name = name.trim().trim_start_matches('@').chars().take(64).collect::<String>().to_ascii_lowercase();
                (!name.is_empty()).then_some(name)
            })
            .take(64)
            .collect();
        for (provider, fallback_name, fallback_color) in [(&mut self.twitch, "Twitch", "#9147FF"), (&mut self.kick, "Kick", "#53FC18"), (&mut self.youtube, "YouTube", "#FF3333")] {
            provider.channel = provider.channel.trim().trim_start_matches('#').chars().take(100).collect();
            provider.display_name = provider.display_name.trim().chars().take(20).collect();
            if provider.display_name.is_empty() { provider.display_name = fallback_name.into(); }
            let color = provider.color.trim().trim_start_matches('#');
            provider.color = if color.len() == 6 && color.chars().all(|c| c.is_ascii_hexdigit()) { format!("#{color}").to_ascii_uppercase() } else { fallback_color.into() };
        }
        self
    }
}

static SETTINGS: OnceLock<RwLock<Settings>> = OnceLock::new();

pub fn current() -> Settings {
    SETTINGS.get_or_init(|| RwLock::new(Settings::default()))
        .read().map(|s| s.clone()).unwrap_or_default()
}

pub fn replace(settings: Settings) {
    if let Ok(mut current) = SETTINGS.get_or_init(|| RwLock::new(Settings::default())).write() {
        *current = settings;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_match_the_documented_config_without_recursive_deserialization() {
        let defaults = Settings::default();
        assert!(defaults.chat.enabled);
        assert_eq!(defaults.twitch.channel, "ale5is14");
        assert_eq!(defaults.kick.channel, "ale5is");
        assert_eq!(defaults.twitch.display_name, "Twitch");
        assert_eq!(defaults.twitch.color, "#9147FF");
        assert_eq!(defaults.pavocoins.display_name, "PavoCoins");
        let parsed = Settings::parse(DEFAULT_CONFIG).unwrap();
        assert_eq!(parsed.twitch.channel, defaults.twitch.channel);
        assert_eq!(parsed.kick.channel, defaults.kick.channel);
        assert_eq!(parsed.youtube.channel, defaults.youtube.channel);
        assert_eq!(parsed.pavocoins.balance_file, "pavocoins-balances.json");
    }

    #[test]
    fn platform_labels_colors_and_chat_format_are_configurable_and_sanitized() {
        let parsed = Settings::parse(r##"
[chat]
message_format = "{platform} | {name}: {message}"

[twitch]
enabled = true
channel = "mychannel"
display_name = "My Stream"
color = "#12abEF"
"##).unwrap();
        assert_eq!(parsed.chat.message_format, "{platform} | {name}: {message}");
        assert_eq!(parsed.twitch.display_name, "My Stream");
        assert_eq!(parsed.twitch.color, "#12ABEF");
        let fallback = Settings::parse(r#"
[twitch]
display_name = ""
color = "not-a-color"
"#).unwrap();
        assert_eq!(fallback.twitch.display_name, "Twitch");
        assert_eq!(fallback.twitch.color, "#9147FF");
    }

    #[test]
    fn provider_channels_are_loaded_from_the_mod_config_and_sanitized() {
        let parsed = Settings::parse(r#"
[twitch]
enabled = true
channel = "  #MyTwitch  "

[kick]
enabled = true
channel = "https://kick.com/MyKick"

[youtube]
enabled = true
channel = "@MyYouTube"
"#).unwrap();
        assert_eq!(parsed.twitch.channel, "MyTwitch");
        assert_eq!(parsed.kick.channel, "https://kick.com/MyKick");
        assert_eq!(parsed.youtube.channel, "@MyYouTube");
        assert!(parsed.twitch.enabled && parsed.kick.enabled && parsed.youtube.enabled);
    }

    #[test]
    fn known_bot_names_are_normalized_and_match_provider_id_or_display_name() {
        let mut settings = Settings::default();
        settings.pavocoins.bot_usernames = vec!["@NightBot".into(), "  ".into(), "CustomBot".into()];
        let coins = settings.sanitized().pavocoins;
        assert_eq!(coins.bot_usernames, vec!["nightbot", "custombot"]);
        assert!(coins.matches_bot("42", "NightBot"));
        assert!(coins.matches_bot("custombot", "Viewer"));
        assert!(!coins.matches_bot("42", "RegularViewer"));
    }

    #[test]
    fn ledger_filename_cannot_escape_the_game_directory() {
        let mut settings = Settings::default();
        settings.pavocoins.balance_file = "../outside.json".into();
        assert_eq!(settings.sanitized().pavocoins.balance_file, "pavocoins-balances.json");
        let mut settings = Settings::default();
        settings.pavocoins.balance_file = "/tmp/outside.json".into();
        assert_eq!(settings.sanitized().pavocoins.balance_file, "pavocoins-balances.json");
    }
}
