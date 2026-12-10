use std::collections::HashMap;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use std::path::Path;
use std::sync::{OnceLock, RwLock};

pub const DEFAULT_REWARDS: &str = "# id|name|cost|command 1 ;; command 2\ndiamond|Diamante x1|100|give {player} minecraft:diamond 1\ngolden_apple|Manzana dorada|250|give {player} minecraft:golden_apple 1\ntroll_combo|Combo troll|500|effect give {player} minecraft:slowness 10 2 true ;; playsound minecraft:entity.creeper.primed master {player} ~ ~ ~ 1 1\n";
static REWARDS: OnceLock<RwLock<Vec<Reward>>> = OnceLock::new();
pub fn replace_rewards(rewards: Vec<Reward>) {
    if let Ok(mut current) = REWARDS.get_or_init(|| RwLock::new(Reward::parse_catalogue(DEFAULT_REWARDS))).write() { *current = rewards; }
}
pub fn rewards() -> Vec<Reward> {
    REWARDS.get_or_init(|| RwLock::new(Reward::parse_catalogue(DEFAULT_REWARDS))).read().map(|r| r.clone()).unwrap_or_default()
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reward {
    pub id: String,
    pub name: String,
    pub cost: u64,
    /// Ordered allowlisted commands executed by one reward redemption.
    pub commands: Vec<String>,
}

impl Reward {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.id.is_empty() || self.id.len() > 32 || !self.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
            return Err("invalid reward id");
        }
        if self.name.trim().is_empty() || self.name.len() > 64
            || self.name.contains(['|', '\n', '\r'])
            || self.name.chars().any(char::is_control) {
            return Err("invalid reward name");
        }
        if self.cost == 0 { return Err("reward cost must be positive"); }
        if self.commands.is_empty() || self.commands.len() > 12 { return Err("a reward needs 1 to 12 commands"); }
        for command in &self.commands {
            let command = command.trim();
            if command.is_empty() || command.len() > 256 { return Err("invalid command"); }
            if command.contains([';', '|', '\n', '\r', '\0']) || command.starts_with('/') || command.contains("..") { return Err("command contains forbidden syntax"); }
            if !command.contains("{player}") { return Err("every command must target {player}"); }
            let without_player = command.replace("{player}", "");
            if command.matches("{player}").count() != 1 || without_player.contains(['{', '}']) { return Err("unsupported command placeholder"); }
            if command.contains("{viewer}") { return Err("viewer-controlled names are not allowed in commands"); }
        }
        Ok(())
    }

    pub fn serialize_catalogue(rewards: &[Self]) -> String {
        let mut output = String::from(
            "# PavoCoins reward catalogue\n# id|name|cost|command 1 ;; command 2\n# The streamer confirms each server-side result with /pavochat confirm.\n"
        );
        for reward in rewards {
            if reward.validate().is_err() { continue; }
            output.push_str(&format!(
                "{}|{}|{}|{}\n",
                reward.id, reward.name, reward.cost, reward.commands.join(" ;; ")
            ));
        }
        output
    }

    pub fn parse_catalogue(input: &str) -> Vec<Self> {
        let mut seen = std::collections::HashSet::new();
        input.lines().filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { return None; }
            let mut parts = line.splitn(4, '|');
            let reward = Self {
                id: parts.next()?.trim().to_owned(),
                name: parts.next()?.trim().to_owned(),
                cost: parts.next()?.trim().parse().ok()?,
                commands: parts.next()?.split(";;").map(|command| command.trim().to_owned()).collect(),
            };
            if reward.validate().is_err() || !seen.insert(reward.id.clone()) {
                return None;
            }
            Some(reward)
        }).collect()
    }}

#[derive(Clone, Default)]
pub struct Economy {
    balances: HashMap<(String, String), u64>,
    last_award: HashMap<(String, String), Instant>,
    redeemed: HashMap<(String, String, String), Instant>,
    last_award_epoch: HashMap<(String, String), u64>,
}

impl Economy {
    fn valid_identity(platform: &str, user_id: &str) -> bool {
        matches!(platform, "twitch" | "kick" | "youtube")
            && !user_id.is_empty()
            && user_id.len() <= 256
            && !user_id.chars().any(char::is_control)
            && user_id.trim() == user_id
    }

    /// Platform + stable provider user ID form the identity; display names may change.
    pub fn award(&mut self, platform: &str, user_id: &str, _display_name: &str, points: u64, interval: Duration, now: Instant) -> u64 {
        if !Self::valid_identity(platform, user_id) || points == 0 { return 0; }
        let key = (platform.to_ascii_lowercase(), user_id.to_owned());
        let now_epoch = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
        let interval_secs = interval.as_secs();
        let cooling_down = if let Some(last) = self.last_award.get(&key) {
            now.saturating_duration_since(*last) < interval
        } else {
            self.last_award_epoch.get(&key).is_some_and(|last| now_epoch.saturating_sub(*last) < interval_secs)
        };
        if cooling_down { return 0; }
        self.last_award.insert(key.clone(), now);
        self.last_award_epoch.insert(key.clone(), now_epoch);
        let balance = self.balances.entry(key).or_default();
        *balance = balance.saturating_add(points);
        points
    }

    pub fn balance(&self, platform: &str, user_id: &str) -> u64 {
        self.balances.get(&(platform.to_ascii_lowercase(), user_id.to_owned())).copied().unwrap_or(0)
    }

    /// Prepare a command sequence without charging the viewer. The host must
    /// call commit_redeem only after every server command has succeeded.
    pub fn prepare_redeem(&self, platform: &str, user_id: &str, reward: &Reward, player: &str, now: Instant) -> Result<Vec<String>, &'static str> {
        reward.validate()?;
        if !Self::valid_identity(platform, user_id) { return Err("invalid viewer identity"); }
        if player != "@s" && (player.is_empty() || !player.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' )) { return Err("invalid player target"); }
        let key = (platform.to_ascii_lowercase(), user_id.to_owned(), reward.id.clone());
        if self.redeemed.get(&key).is_some_and(|last| now.saturating_duration_since(*last) < Duration::from_secs(3)) {
            return Err("redemption cooldown");
        }
        if self.balance(platform, user_id) < reward.cost { return Err("not enough points"); }
        Ok(reward.commands.iter().map(|command| command.replace("{player}", player)).collect())
    }

    /// Commit a prepared redemption after successful server-side execution.
    pub fn commit_redeem(&mut self, platform: &str, user_id: &str, reward: &Reward, now: Instant) -> Result<(), &'static str> {
        reward.validate()?;
        if !Self::valid_identity(platform, user_id) { return Err("invalid viewer identity"); }
        self.redeemed.retain(|_, last| now.saturating_duration_since(*last) < Duration::from_secs(3));
        let platform = platform.to_ascii_lowercase();
        let key = (platform.clone(), user_id.to_owned());
        let redemption_key = (platform, user_id.to_owned(), reward.id.clone());
        if self.redeemed.get(&redemption_key).is_some_and(|last| now.saturating_duration_since(*last) < Duration::from_secs(3)) {
            return Err("redemption cooldown");
        }
        let balance = self.balances.entry(key).or_default();
        if *balance < reward.cost { return Err("not enough points"); }
        *balance -= reward.cost;
        self.redeemed.insert(redemption_key, now);
        Ok(())
    }

    /// Convenience transaction for hosts that can execute commands immediately.
    pub fn redeem(&mut self, platform: &str, user_id: &str, reward: &Reward, player: &str, now: Instant) -> Result<Vec<String>, &'static str> {
        let commands = self.prepare_redeem(platform, user_id, reward, player, now)?;
        self.commit_redeem(platform, user_id, reward, now)?;
        Ok(commands)
    }

    /// Load persistent balances. Invalid or unreadable files are reported, never silently reset.
    pub fn load(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("read ledger: {e}"))?;
        let value: horizon_client::mod_api::serde_json::Value =
            horizon_client::mod_api::serde_json::from_slice(&bytes)
                .map_err(|e| format!("parse ledger: {e}"))?;
        let object = value.as_object().ok_or("ledger root must be an object")?;
        let mut economy = Self::default();

        // Version 2 stores nested platform/user objects, avoiding ambiguous
        // "platform:user-id" keys when provider IDs contain a colon.
        if let Some(balances) = object.get("balances").and_then(|v| v.as_object()) {
            for (platform, users) in balances {
                if let Some(users) = users.as_object() {
                    for (user_id, value) in users {
                        if let Some(balance) = value.as_u64() {
                            if matches!(platform.as_str(), "twitch" | "kick" | "youtube") && !user_id.is_empty()
                                && user_id.len() <= 256
                                && balance <= 9_000_000_000_000_000 {
                                economy.balances.insert((platform.to_ascii_lowercase(), user_id.clone()), balance);
                            }
                        }
                    }
                } else if let Some(balance) = users.as_u64() {
                    // Read version-1 ledgers for backwards compatibility.
                    if let Some((platform, user_id)) = platform.split_once(':') {
                        if !platform.is_empty() && !user_id.is_empty() && user_id.len() <= 256 {
                            economy.balances.insert((platform.to_ascii_lowercase(), user_id.to_owned()), balance);
                        }
                    }
                }
            }
        }
        if let Some(awards) = object.get("last_award_epoch").and_then(|v| v.as_object()) {
            for (platform, users) in awards {
                if let Some(users) = users.as_object() {
                    for (user_id, value) in users {
                        if let Some(epoch) = value.as_u64() {
                            if matches!(platform.as_str(), "twitch" | "kick" | "youtube") && !user_id.is_empty()
                                && user_id.len() <= 256 {
                                economy.last_award_epoch.insert((platform.to_ascii_lowercase(), user_id.clone()), epoch);
                            }
                        }
                    }
                } else if let Some(epoch) = users.as_u64() {
                    if let Some((provider, user_id)) = platform.split_once(':') {
                        if !provider.is_empty() && !user_id.is_empty() && user_id.len() <= 256 {
                            economy.last_award_epoch.insert((provider.to_ascii_lowercase(), user_id.to_owned()), epoch);
                        }
                    }
                }
            }
        }
        Ok(economy)
    }

    /// Atomic snapshot: write a sibling temporary file then rename it.
    pub fn save_atomic(&self, path: &Path) -> Result<(), String> {
        use horizon_client::mod_api::serde_json::{Map, Value};

        fn nested_snapshot<T: Copy + Into<Value>>(
            values: &HashMap<(String, String), T>,
        ) -> Map<String, Value> {
            let mut outer = Map::new();
            for ((platform, user_id), value) in values {
                let users = outer.entry(platform.clone())
                    .or_insert_with(|| Value::Object(Map::new()));
                if let Some(users) = users.as_object_mut() {
                    users.insert(user_id.clone(), (*value).into());
                }
            }
            outer
        }

        let value = horizon_client::mod_api::serde_json::json!({
            "version": 2,
            "balances": nested_snapshot(&self.balances),
            "last_award_epoch": nested_snapshot(&self.last_award_epoch)
        });
        let bytes = horizon_client::mod_api::serde_json::to_vec_pretty(&value)
            .map_err(|e| format!("encode ledger: {e}"))?;
        if let Some(parent) = path.parent().filter(|parent| !parent.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("create ledger directory: {e}"))?;
        }

        let mut temp_name = path.as_os_str().to_owned();
        temp_name.push(".tmp");
        let temp = std::path::PathBuf::from(temp_name);
        std::fs::write(&temp, bytes).map_err(|e| format!("write ledger: {e}"))?;

        // std::fs::rename does not replace an existing destination on Windows.
        // Preserve the previous snapshot as a backup and restore it on failure.
        let mut backup_name = path.as_os_str().to_owned();
        backup_name.push(".bak");
        let backup = std::path::PathBuf::from(backup_name);
        let had_previous = path.exists();
        if had_previous {
            let _ = std::fs::remove_file(&backup);
            std::fs::rename(path, &backup)
                .map_err(|e| {
                    let _ = std::fs::remove_file(&temp);
                    format!("backup previous ledger: {e}")
                })?;
        }
        if let Err(error) = std::fs::rename(&temp, path) {
            if had_previous {
                let _ = std::fs::rename(&backup, path);
            }
            let _ = std::fs::remove_file(&temp);
            return Err(format!("replace ledger: {error}"));
        }
        if had_previous {
            let _ = std::fs::remove_file(backup);
        }
        Ok(())
    }

    pub fn refund(&mut self, platform: &str, user_id: &str, reward: &Reward) {
        let platform = platform.to_ascii_lowercase();
        let balance = self.balances.entry((platform.clone(), user_id.to_owned())).or_default();
        *balance = balance.saturating_add(reward.cost);
        self.redeemed.remove(&(platform, user_id.to_owned(), reward.id.clone()));
    }
}
