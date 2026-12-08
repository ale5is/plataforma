use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reward {
    pub id: String,
    pub name: String,
    pub cost: u64,
    /// Local allowlisted command; viewer input is never parsed as a command.
    pub command: String,
}

impl Reward {
    pub fn validate(&self) -> Result<(), &'static str> {
        if self.id.is_empty() || self.id.len() > 32 || !self.id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-') {
            return Err("invalid reward id");
        }
        if self.name.trim().is_empty() || self.name.len() > 64 { return Err("invalid reward name"); }
        if self.cost == 0 { return Err("reward cost must be positive"); }
        if self.command.trim().is_empty() || self.command.len() > 256 { return Err("invalid command"); }
        if self.command.contains([';', '\n', '\r', '\0']) || self.command.starts_with('/') || self.command.contains("..") {
            return Err("command contains forbidden syntax");
        }
        if !self.command.contains("{player}") { return Err("command must explicitly target {player}"); }
        if self.command.matches("{player}").count() != 1 || self.command.contains('{') && !self.command.contains("{player}") {
            return Err("unsupported command placeholder");
        }
        if self.command.contains("{viewer}") { return Err("viewer-controlled names are not allowed in commands"); }
        Ok(())
    }

    pub fn parse_catalogue(input: &str) -> Vec<Self> {
        input.lines().filter_map(|line| {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') { return None; }
            let mut parts = line.splitn(4, '|');
            let reward = Self {
                id: parts.next()?.trim().to_owned(),
                name: parts.next()?.trim().to_owned(),
                cost: parts.next()?.trim().parse().ok()?,
                command: parts.next()?.trim().to_owned(),
            };
            reward.validate().ok().map(|_| reward)
        }).collect()
    }
}

#[derive(Default)]
pub struct Economy {
    balances: HashMap<(String, String), u64>,
    last_award: HashMap<(String, String), Instant>,
    redeemed: HashMap<(String, String, String), Instant>,
}

impl Economy {
    /// Platform + stable provider user ID form the identity; display names may change.
    pub fn award(&mut self, platform: &str, user_id: &str, _display_name: &str, points: u64, interval: Duration, now: Instant) -> u64 {
        if platform.is_empty() || user_id.is_empty() || points == 0 { return 0; }
        let key = (platform.to_ascii_lowercase(), user_id.to_owned());
        if self.last_award.get(&key).is_some_and(|last| now.saturating_duration_since(*last) < interval) { return 0; }
        self.last_award.insert(key.clone(), now);
        let balance = self.balances.entry(key).or_default();
        *balance = balance.saturating_add(points);
        points
    }

    pub fn balance(&self, platform: &str, user_id: &str) -> u64 {
        self.balances.get(&(platform.to_ascii_lowercase(), user_id.to_owned())).copied().unwrap_or(0)
    }

    /// Deducts before returning the allowlisted command for dispatch. A caller
    /// must persist the ledger before executing the command and refund on failure.
    pub fn redeem(&mut self, platform: &str, user_id: &str, reward: &Reward, player: &str, now: Instant) -> Result<String, &'static str> {
        reward.validate()?;
        if player.is_empty() || !player.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' ) { return Err("invalid player name"); }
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
        Ok(reward.command.replace("{player}", player))
    }

    pub fn refund(&mut self, platform: &str, user_id: &str, reward: &Reward) {
        let balance = self.balances.entry((platform.to_ascii_lowercase(), user_id.to_owned())).or_default();
        *balance = balance.saturating_add(reward.cost);
    }
}
