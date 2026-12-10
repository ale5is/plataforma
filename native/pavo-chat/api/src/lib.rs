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
    ClientStoppingEvent, CommandEvent, CommandsEvent, ConfigLoadingEvent, ConfigReloadingEvent, Flow, Hooks, Host,
    GuiLayerPostEvent, NativeConfig, NativeConfigKind, NativeMod, RegisterConfigsEvent, ScreenMouseButtonPressedPreEvent,
    ModsEvent, ScreenRenderPostEvent, ScreenCharTypedPreEvent, ScreenKeyPressedPreEvent, SettingsClickEvent, SettingsEvent, Text,
};
use std::sync::{Mutex, OnceLock};

pub fn hooks() -> Box<dyn Hooks> {
    Box::new(PavoChat)
}

struct PavoChat;

#[derive(Default)]
struct RewardEditorState {
    active: bool,
    rewards: Vec<economy::Reward>,
    page: usize,
    selected: usize,
    focused: usize,
    selected_command: usize,
    draft_id: String,
    draft_name: String,
    draft_cost: String,
    draft_commands: String,
    close_requested: bool,
    status: String,
}

static REWARD_EDITOR: OnceLock<Mutex<RewardEditorState>> = OnceLock::new();
const EDITOR_PAGE_SIZE: usize = 3;

fn editor_state() -> &'static Mutex<RewardEditorState> {
    REWARD_EDITOR.get_or_init(|| Mutex::new(RewardEditorState::default()))
}

fn load_reward_draft(state: &mut RewardEditorState) {
    if let Some(reward) = state.rewards.get(state.selected) {
        state.draft_id = reward.id.clone();
        state.draft_name = reward.name.clone();
        state.draft_cost = reward.cost.to_string();
        state.draft_commands = reward.commands.join(" ;; ");
        state.selected_command = state.selected_command.min(reward.commands.len().saturating_sub(1));
        state.focused = 0;
    } else {
        state.draft_id.clear();
        state.draft_name.clear();
        state.draft_cost.clear();
        state.draft_commands.clear();
    }
}
fn apply_reward_draft(state: &mut RewardEditorState) -> Result<(), String> {
    let cost = state.draft_cost.trim().parse::<u64>().map_err(|_| "El precio debe ser un número.".to_owned())?;
    let commands = state.draft_commands.split(";;").map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect::<Vec<_>>();
    let reward = economy::Reward {
        id: state.draft_id.trim().to_owned(),
        name: state.draft_name.trim().to_owned(),
        cost,
        commands,
    };
    reward.validate().map_err(|e| e.to_owned())?;
    if state.rewards.iter().enumerate().any(|(i, other)| i != state.selected && other.id == reward.id) {
        return Err("Ya existe una recompensa con ese ID.".into());
    }
    if state.selected >= state.rewards.len() { return Err("Selecciona una recompensa.".into()); }
    state.rewards[state.selected] = reward;
    Ok(())
}

#[derive(Default)]
struct ChannelEditorState {
    active: bool,
    close_requested: bool,
    page: usize,
    channels: [String; 3],
    display_names: [String; 3],
    colors: [String; 3],
    message_format: String,
    bot_usernames: String,
    coins_enabled: bool,
    coins_name: String,
    coins_interval: String,
    coins_points: String,
    ignore_bots: bool,
    ignore_owner: bool,
    enabled: [bool; 3],
    show: [bool; 3],
    chat_enabled: bool,
    show_badge: bool,
    max_messages: usize,
    focused: usize,
    status: String,
}
static CHANNEL_EDITOR: OnceLock<Mutex<ChannelEditorState>> = OnceLock::new();
fn channel_editor() -> &'static Mutex<ChannelEditorState> {
    CHANNEL_EDITOR.get_or_init(|| Mutex::new(ChannelEditorState::default()))
}
fn open_channel_editor(host: &mut dyn Host) {
    if let Ok(mut rewards) = editor_state().lock() {
        rewards.active = false;
        rewards.close_requested = false;
    }
    let config = settings::current();
    if let Ok(mut state) = channel_editor().lock() {
        state.active = true;
        state.close_requested = false;
        state.page = 0;
        state.channels = [config.twitch.channel, config.kick.channel, config.youtube.channel];
        state.display_names = [config.twitch.display_name, config.kick.display_name, config.youtube.display_name];
        state.colors = [config.twitch.color, config.kick.color, config.youtube.color];
        state.message_format = config.chat.message_format;
        state.bot_usernames = config.pavocoins.bot_usernames.join(", ");
        state.coins_enabled = config.pavocoins.enabled;
        state.coins_name = config.pavocoins.display_name;
        state.coins_interval = config.pavocoins.award_interval_minutes.to_string();
        state.coins_points = config.pavocoins.points_per_interval.to_string();
        state.ignore_bots = config.pavocoins.ignore_bots;
        state.ignore_owner = config.pavocoins.ignore_owner;
        state.enabled = [config.twitch.enabled, config.kick.enabled, config.youtube.enabled];
        state.show = [config.chat.show_twitch, config.chat.show_kick, config.chat.show_youtube];
        state.chat_enabled = config.chat.enabled;
        state.show_badge = config.chat.show_platform_badge;
        state.max_messages = config.chat.max_visible_messages;
        state.focused = 0;
        state.status.clear();
    }
    if !host.mod_screen_open("pavo_chat") {
        if let Ok(mut state) = channel_editor().lock() {
            state.status = "No se pudo abrir la pantalla de configuración.".into();
        }
    }
}
fn serialize_channel_config(config: &settings::Settings) -> String {
    let quote = |value: &str| format!("{:?}", value);
    let bots = config.pavocoins.bot_usernames.iter().map(|name| quote(name)).collect::<Vec<_>>().join(", ");
    let content = format!(r#"[chat]
enabled = {}
show_twitch = {}
show_kick = {}
show_youtube = {}
show_platform_badge = {}
max_visible_messages = {}
message_format = {}

[twitch]
enabled = {}
channel = {}
display_name = {}
color = {}

[kick]
enabled = {}
channel = {}
display_name = {}
color = {}

[youtube]
enabled = {}
channel = {}
display_name = {}
color = {}

[pavocoins]
enabled = {}
display_name = {}
award_interval_minutes = {}
points_per_interval = {}
ignore_bots = {}
ignore_owner = {}
balance_file = {}
bot_usernames = [{}]
"#,
        config.chat.enabled, config.chat.show_twitch, config.chat.show_kick, config.chat.show_youtube,
        config.chat.show_platform_badge, config.chat.max_visible_messages, quote(&config.chat.message_format),
        config.twitch.enabled, quote(&config.twitch.channel), quote(&config.twitch.display_name), quote(&config.twitch.color),
        config.kick.enabled, quote(&config.kick.channel), quote(&config.kick.display_name), quote(&config.kick.color),
        config.youtube.enabled, quote(&config.youtube.channel), quote(&config.youtube.display_name), quote(&config.youtube.color),
        config.pavocoins.enabled, quote(&config.pavocoins.display_name),
        config.pavocoins.award_interval_minutes, config.pavocoins.points_per_interval,
        config.pavocoins.ignore_bots, config.pavocoins.ignore_owner,
        quote(&config.pavocoins.balance_file), bots
    );
    content
}

fn save_channel_editor(host: &dyn Host, state: &mut ChannelEditorState) {
    let mut config = settings::current();
    config.chat.enabled = state.chat_enabled;
    config.chat.show_platform_badge = state.show_badge;
    config.chat.max_visible_messages = state.max_messages.clamp(1, 20);
    config.twitch.enabled = state.enabled[0];
    config.kick.enabled = state.enabled[1];
    config.youtube.enabled = state.enabled[2];
    config.chat.show_twitch = state.show[0];
    config.chat.show_kick = state.show[1];
    config.chat.show_youtube = state.show[2];
    config.twitch.channel = state.channels[0].trim().to_owned();
    config.kick.channel = state.channels[1].trim().to_owned();
    config.youtube.channel = state.channels[2].trim().to_owned();
    config.twitch.display_name = state.display_names[0].trim().to_owned();
    config.kick.display_name = state.display_names[1].trim().to_owned();
    config.youtube.display_name = state.display_names[2].trim().to_owned();
    config.twitch.color = state.colors[0].trim().to_owned();
    config.kick.color = state.colors[1].trim().to_owned();
    config.youtube.color = state.colors[2].trim().to_owned();
    config.chat.message_format = state.message_format.trim().to_owned();
    config.pavocoins.enabled = state.coins_enabled;
    config.pavocoins.display_name = state.coins_name.trim().to_owned();
    config.pavocoins.award_interval_minutes = state.coins_interval.parse().unwrap_or(config.pavocoins.award_interval_minutes);
    config.pavocoins.points_per_interval = state.coins_points.parse().unwrap_or(config.pavocoins.points_per_interval);
    config.pavocoins.ignore_bots = state.ignore_bots;
    config.pavocoins.ignore_owner = state.ignore_owner;
    config.pavocoins.bot_usernames = state.bot_usernames.split(',').map(str::trim).filter(|name| !name.is_empty()).map(str::to_owned).collect();
    let content = serialize_channel_config(&config);
    let result = (|| -> Result<(), String> {
        let parsed = settings::Settings::parse(&content).map_err(|error| error.to_string())?;
        let content = serialize_channel_config(&parsed);
        let directory = host.config_dir()?;
        let path = directory.join("pavo_chat-client.toml");
        let temporary = path.with_extension("toml.tmp");
        std::fs::write(&temporary, &content).map_err(|error| error.to_string())?;
        if path.exists() {
            let backup = path.with_extension("toml.bak");
            let _ = std::fs::remove_file(&backup);
            std::fs::rename(&path, &backup).map_err(|error| error.to_string())?;
            if let Err(error) = std::fs::rename(&temporary, &path) {
                let _ = std::fs::rename(&backup, &path);
                return Err(error.to_string());
            }
            let _ = std::fs::remove_file(backup);
        } else {
            std::fs::rename(&temporary, &path).map_err(|error| error.to_string())?;
        }
        let ledger_path = directory.join(parsed.pavocoins.balance_file.clone());
        settings::replace(parsed);
        runtime::set_ledger_path(ledger_path);
        Ok(())
    })();
    state.status = match result {
        Ok(()) => "Canales y opciones guardados. Las conexiones se actualizarán automáticamente.".into(),
        Err(error) => format!("No se pudo guardar la configuración: {error}"),
    };
}
fn draw_channel_editor(host: &dyn Host, event: &mut ScreenRenderPostEvent<'_>) {
    if host.mod_screen() != Some("pavo_chat") { return; }
    let Ok(state) = channel_editor().lock() else { return; };
    if !state.active { return; }
    let [ox, oy, sw, sh] = event.screen.rect;
    let w = 560.0_f32.min((sw - 16.0).max(320.0));
    let h = 340.0_f32.min((sh - 16.0).max(300.0));
    let x = ox + (sw - w) * 0.5;
    let y = oy + (sh - h) * 0.5;
    host.fill(event.batch, [x, y, w, h], 0xE5101724);
    host.fill(event.batch, [x, y, w, 38.0], 0xFF20344D);
    host.text(event.batch, if state.page == 0 { "Pavo Chat — Canales y filtros" } else if state.page == 1 { "Pavo Chat — Nombres, colores y formato" } else { "PavoCoins — Economía" }, [x + 16.0, y + 13.0], 0xFFFFFF, true);
    if state.page == 0 {
        host.text(event.batch, "Selecciona un canal y escribe su nombre o URL.", [x + 16.0, y + 52.0], 0xD6E2F0, false);
        let labels = ["Twitch", "Kick", "YouTube"];
        for i in 0..3 {
            let row = y + 82.0 + i as f32 * 58.0;
            host.fill(event.batch, [x + 14.0, row, w - 28.0, 48.0], if state.focused == i { 0xD13A5878 } else { 0x90232F40 });
            host.text(event.batch, labels[i], [x + 24.0, row + 8.0], 0xFFFFFF, true);
            host.text(event.batch, if state.enabled[i] { "Conectar: SI" } else { "Conectar: NO" }, [x + 104.0, row + 8.0], if state.enabled[i] { 0x72D6A0 } else { 0xF0A0A0 }, false);
            host.text(event.batch, if state.show[i] { "Mostrar: SI" } else { "Mostrar: NO" }, [x + 218.0, row + 8.0], if state.show[i] { 0x72D6A0 } else { 0xF0A0A0 }, false);
            let value = if state.channels[i].is_empty() { "(sin canal)" } else { &state.channels[i] };
            host.text(event.batch, value, [x + 24.0, row + 29.0], 0xD6E2F0, false);
            host.text(event.batch, "Editar", [x + w - 72.0, row + 18.0], 0xFFFFFF, true);
        }
        let yb = y + 270.0;
        host.text(event.batch, if state.chat_enabled { "[X] Chat habilitado" } else { "[ ] Chat habilitado" }, [x + 18.0, yb], 0xFFFFFF, false);
        host.text(event.batch, if state.show_badge { "[X] Mostrar plataforma" } else { "[ ] Mostrar plataforma" }, [x + 210.0, yb], 0xFFFFFF, false);
        host.text(event.batch, &format!("Mensajes: {}   [-]   [+]", state.max_messages), [x + 18.0, yb + 22.0], 0xD6E2F0, false);
    } else if state.page == 1 {
        host.text(event.batch, "Edita los nombres visibles, el color hexadecimal y el formato.", [x + 16.0, y + 52.0], 0xD6E2F0, false);
        let fields = [
            ("Nombre Twitch", state.display_names[0].as_str()),
            ("Color Twitch", state.colors[0].as_str()),
            ("Nombre Kick", state.display_names[1].as_str()),
            ("Color Kick", state.colors[1].as_str()),
            ("Nombre YouTube", state.display_names[2].as_str()),
            ("Color YouTube", state.colors[2].as_str()),
            ("Formato", state.message_format.as_str()),
        ];
        for (i, (label, value)) in fields.iter().enumerate() {
            let row = y + 72.0 + i as f32 * 29.0;
            host.text(event.batch, label, [x + 18.0, row + 10.0], 0xD6E2F0, true);
            host.fill(event.batch, [x + 148.0, row, w - 166.0, 24.0], if state.focused == i { 0xD13A5878 } else { 0x90232F40 });
            host.text(event.batch, value, [x + 156.0, row + 8.0], 0xFFFFFF, false);
        }
    } else {
        host.text(event.batch, "Configura el nombre de la moneda y la entrega periódica.", [x + 16.0, y + 52.0], 0xD6E2F0, false);
        let fields = [
            ("Nombre", state.coins_name.as_str()),
            ("Intervalo (min)", state.coins_interval.as_str()),
            ("Puntos / intervalo", state.coins_points.as_str()),
            ("Bots (coma)", state.bot_usernames.as_str()),
        ];
        for (i, (label, value)) in fields.iter().enumerate() {
            let row = y + 72.0 + i as f32 * 34.0;
            host.text(event.batch, label, [x + 18.0, row + 10.0], 0xD6E2F0, true);
            host.fill(event.batch, [x + 190.0, row, w - 208.0, 28.0], if state.focused == i { 0xD13A5878 } else { 0x90232F40 });
            let shown = value.chars().take(42).collect::<String>();
            host.text(event.batch, &shown, [x + 198.0, row + 9.0], 0xFFFFFF, false);
        }
        host.fill(event.batch, [x + 14.0, y + 214.0, 198.0, 24.0], if state.focused == 4 { 0xD13A5878 } else { 0x00232F40 });
        host.text(event.batch, if state.coins_enabled { "[X] PavoCoins habilitado" } else { "[ ] PavoCoins habilitado" }, [x + 18.0, y + 222.0], 0xFFFFFF, false);
        host.fill(event.batch, [x + 14.0, y + 242.0, 200.0, 24.0], if state.focused == 5 { 0xD13A5878 } else { 0x00232F40 });
        host.text(event.batch, if state.ignore_bots { "[X] Ignorar bots" } else { "[ ] Ignorar bots" }, [x + 18.0, y + 250.0], 0xFFFFFF, false);
        host.fill(event.batch, [x + 226.0, y + 242.0, 190.0, 24.0], if state.focused == 6 { 0xD13A5878 } else { 0x00232F40 });
        host.text(event.batch, if state.ignore_owner { "[X] Ignorar streamer" } else { "[ ] Ignorar streamer" }, [x + 230.0, y + 250.0], 0xFFFFFF, false);
    }
    let by = y + h - 34.0;
    host.fill(event.batch, [x + 14.0, by, 90.0, 24.0], 0xFF344B65);
    host.text(event.batch, match state.page { 0 => "Canales", 1 => "Formato", _ => "PavoCoins" }, [x + 24.0, by + 8.0], 0xFFFFFF, true);
    host.fill(event.batch, [x + w - 188.0, by, 82.0, 24.0], 0xFF365B7A);
    host.text(event.batch, "Guardar", [x + w - 170.0, by + 8.0], 0xFFFFFF, true);
    host.fill(event.batch, [x + w - 96.0, by, 82.0, 24.0], 0xFF4A3B42);
    host.text(event.batch, "Cerrar", [x + w - 78.0, by + 8.0], 0xFFFFFF, true);
    if !state.status.is_empty() { host.text(event.batch, &state.status, [x + 116.0, by + 8.0], 0xD6E2F0, false); }
}

fn click_channel_editor(host: &dyn Host, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    if host.mod_screen() != Some("pavo_chat") || event.button != 0 || !channel_editor().lock().map(|s| s.active).unwrap_or(false) { return Flow::Continue; }
    let [ox, oy, sw, sh] = event.screen.rect;
    let w = 560.0_f32.min((sw - 16.0).max(320.0));
    let h = 340.0_f32.min((sh - 16.0).max(300.0));
    let x = ox + (sw - w) * 0.5;
    let y = oy + (sh - h) * 0.5;
    let [mx, my] = event.screen.mouse;
    if mx < x || mx > x + w || my < y || my > y + h { return Flow::Cancel; }
    let Ok(mut state) = channel_editor().lock() else { return Flow::Cancel; };
    if state.page == 0 {
        if (y + 82.0..y + 256.0).contains(&my) {
            let i = ((my - (y + 82.0)) / 58.0).floor() as usize;
            if i < 3 {
                state.focused = i;
                if mx >= x + 90.0 && mx < x + 200.0 { state.enabled[i] = !state.enabled[i]; }
                else if mx >= x + 200.0 && mx < x + 300.0 { state.show[i] = !state.show[i]; }
            }
            return Flow::Cancel;
        }
        let yb = y + 270.0;
        if (yb - 8.0..yb + 16.0).contains(&my) {
            if mx < x + 200.0 { state.chat_enabled = !state.chat_enabled; }
            else if mx < x + 390.0 { state.show_badge = !state.show_badge; }
            return Flow::Cancel;
        }
        if (yb + 16.0..yb + 40.0).contains(&my) {
            if mx < x + 100.0 { state.max_messages = state.max_messages.saturating_sub(1).max(1); }
            else if mx < x + 190.0 { state.max_messages = (state.max_messages + 1).min(20); }
            return Flow::Cancel;
        }
    } else if state.page == 1 && (y + 72.0..y + 275.0).contains(&my) {
        state.focused = ((my - (y + 72.0)) / 29.0).floor() as usize;
        return Flow::Cancel;
    } else if state.page == 2 && (y + 72.0..y + 210.0).contains(&my) {
        state.focused = (((my - (y + 72.0)) / 34.0).floor() as usize).min(3);
        return Flow::Cancel;
    } else if state.page == 2 && my >= y + 216.0 && my < y + 272.0 {
        if my < y + 244.0 { state.focused = 4; state.coins_enabled = !state.coins_enabled; }
        else if mx < x + 220.0 { state.focused = 5; state.ignore_bots = !state.ignore_bots; }
        else { state.focused = 6; state.ignore_owner = !state.ignore_owner; }
        return Flow::Cancel;
    }
    if my >= y + h - 38.0 {
        if mx < x + 110.0 {
            state.page = (state.page + 1) % 3;
            state.focused = 0;
        } else if mx >= x + w - 194.0 && mx < x + w - 100.0 {
            save_channel_editor(host, &mut state);
        } else if mx >= x + w - 100.0 {
            state.close_requested = true;
        }
    }
    Flow::Cancel
}

fn open_reward_editor(host: &mut dyn Host) {
    if let Ok(mut config_state) = channel_editor().lock() { config_state.active = false; config_state.close_requested = false; }
    if let Ok(mut state) = editor_state().lock() {
        state.active = true;
        state.close_requested = false;
        state.rewards = economy::rewards();
        state.page = 0;
        state.selected = 0;
        state.status.clear();
        load_reward_draft(&mut state);
    }
    if !host.mod_screen_open("pavo_chat") {
        if let Ok(mut state) = editor_state().lock() {
            state.active = false;
            state.status = "No se pudo abrir la ventana en esta pantalla.".into();
        }
    }
}

fn save_reward_editor(host: &dyn Host, state: &mut RewardEditorState) {
    if !state.rewards.is_empty() {
        if let Err(error) = apply_reward_draft(state) { state.status = error; return; }
    }
    let content = economy::Reward::serialize_catalogue(&state.rewards);
    let result = (|| -> Result<(), String> {
        let directory = host.config_dir()?;
        let path = directory.join("pavo-chat").join("pavocoins-rewards.txt");
        let parent = path.parent().ok_or("invalid reward catalogue path")?;
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
        let temporary = path.with_extension("txt.tmp");
        std::fs::write(&temporary, content).map_err(|error| error.to_string())?;
        if path.exists() {
            let backup = path.with_extension("txt.bak");
            let _ = std::fs::remove_file(&backup);
            std::fs::rename(&path, &backup).map_err(|error| error.to_string())?;
            if let Err(error) = std::fs::rename(&temporary, &path) {
                let _ = std::fs::rename(&backup, &path);
                let _ = std::fs::remove_file(&temporary);
                return Err(error.to_string());
            }
            let _ = std::fs::remove_file(backup);
        } else {
            std::fs::rename(&temporary, &path).map_err(|error| error.to_string())?;
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            economy::replace_rewards(state.rewards.clone());
            state.status = "Recompensas guardadas en config/pavo-chat/.".into();
        }
        Err(error) => state.status = format!("No se pudo guardar: {error}"),
    }
}

fn draw_reward_editor(host: &dyn Host, event: &mut ScreenRenderPostEvent<'_>) {
    if host.mod_screen() != Some("pavo_chat") || channel_editor().lock().map(|s| s.active).unwrap_or(false) { return; }
    let Ok(state) = editor_state().lock() else { return; };
    if !state.active { return; }
    let [ox, oy, sw, sh] = event.screen.rect;
    let w = 640.0_f32.min((sw - 16.0).max(320.0));
    let h = 480.0_f32.min((sh - 16.0).max(420.0));
    let x = ox + (sw - w) * 0.5;
    let y = oy + (sh - h) * 0.5;
    host.fill(event.batch, [x, y, w, h], 0xE5101724);
    host.fill(event.batch, [x, y, w, 38.0], 0xFF20344D);
    host.text(event.batch, "PavoCoins — Recompensas", [x + 16.0, y + 13.0], 0xFFFFFF, true);
    host.text(event.batch, "Edita ID, nombre, precio y secuencia. Usa ;; para separar comandos.", [x + 16.0, y + 48.0], 0xD6E2F0, false);
    let pages = state.rewards.len().div_ceil(EDITOR_PAGE_SIZE).max(1);
    let page = state.page.min(pages - 1);
    let start = page * EDITOR_PAGE_SIZE;
    for slot in 0..EDITOR_PAGE_SIZE {
        let index = start + slot;
        let row_y = y + 68.0 + slot as f32 * 52.0;
        if let Some(reward) = state.rewards.get(index) {
            host.fill(event.batch, [x + 14.0, row_y, w - 28.0, 46.0], if index == state.selected { 0xD13A5878 } else { 0x90232F40 });
            host.text(event.batch, &format!("{} — {} — {} PavoCoins", reward.id, reward.name, reward.cost), [x + 24.0, row_y + 12.0], 0xFFFFFF, true);
            host.text(event.batch, &format!("{} comando(s)", reward.commands.len()), [x + w - 126.0, row_y + 30.0], 0xC5D2E1, false);
        } else {
            host.fill(event.batch, [x + 14.0, row_y, w - 28.0, 46.0], 0x70202B3B);
        }
    }
    let fields = [
        ("ID", state.draft_id.as_str()),
        ("Nombre", state.draft_name.as_str()),
        ("Precio", state.draft_cost.as_str()),
        ("Comandos", state.draft_commands.as_str()),
    ];
    for (i, (label, value)) in fields.iter().enumerate() {
        let fy = y + 232.0 + i as f32 * 28.0;
        host.text(event.batch, label, [x + 18.0, fy + 11.0], 0xD6E2F0, true);
        host.fill(event.batch, [x + 108.0, fy, w - 126.0, 24.0], if state.focused == i { 0xD13A5878 } else { 0x90232F40 });
        let shown = if value.is_empty() { "(vacío)" } else { value };
        let clipped = shown.chars().take(if i == 3 { 74 } else { 58 }).collect::<String>();
        host.text(event.batch, &clipped, [x + 116.0, fy + 8.0], 0xFFFFFF, false);
    }
    let command_count = state.draft_commands.split(";;").filter(|s| !s.trim().is_empty()).count();
    host.text(event.batch, &format!("Comando seleccionado: {} / {}", state.selected_command + 1, command_count.max(1)), [x + 18.0, y + 350.0], 0xD6E2F0, false);
    let buttons = [
        ("Nueva", x + 14.0, 64.0), ("Eliminar", x + 82.0, 72.0),
        ("Cmd ↑", x + 158.0, 62.0), ("Cmd ↓", x + 224.0, 62.0),
        ("+ Cmd", x + 290.0, 62.0), ("- Cmd", x + 356.0, 62.0),
        ("Anterior", x + w - 194.0, 82.0), ("Siguiente", x + w - 108.0, 94.0),
    ];
    for (label, bx, bw) in buttons {
        host.fill(event.batch, [bx, y + 370.0, bw, 26.0], 0xFF344B65);
        host.text(event.batch, label, [bx + 7.0, y + 387.0], 0xFFFFFF, false);
    }
    host.fill(event.batch, [x + w - 190.0, y + h - 36.0, 84.0, 26.0], 0xFF276747);
    host.text(event.batch, "Guardar", [x + w - 172.0, y + h - 18.0], 0xFFFFFF, true);
    host.fill(event.batch, [x + w - 96.0, y + h - 36.0, 82.0, 26.0], 0xFF4A3B42);
    host.text(event.batch, "Cerrar", [x + w - 78.0, y + h - 18.0], 0xFFFFFF, true);
    host.text(event.batch, "Tab: cambiar campo · Enter: aplicar · Escape: cerrar", [x + 18.0, y + h - 18.0], 0xA9BED4, false);
    if !state.status.is_empty() { host.text(event.batch, &state.status, [x + 18.0, y + h - 52.0], 0xD6E2F0, false); }
}

fn reload_configs(host: &dyn Host) -> String {
    let directory = match host.config_dir() {
        Ok(directory) => directory,
        Err(error) => return format!("No se pudo acceder a config/: {error}"),
    };
    let settings_path = directory.join("pavo_chat-client.toml");
    let rewards_path = directory.join("pavo-chat").join("pavocoins-rewards.txt");

    let settings_text = match std::fs::read_to_string(&settings_path) {
        Ok(text) => text,
        Err(error) => return format!("No se pudo leer pavo_chat-client.toml: {error}"),
    };
    let parsed = match settings::Settings::parse(&settings_text) {
        Ok(settings) => settings,
        Err(error) => return format!("Configuración inválida; se conservaron los valores anteriores: {error}"),
    };
    let rewards_text = match std::fs::read_to_string(&rewards_path) {
        Ok(text) => Some(text),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(error) => return format!("No se pudo leer el catálogo PavoCoins: {error}"),
    };

    let ledger_path = directory.join(parsed.pavocoins.balance_file.clone());
    settings::replace(parsed);
    runtime::set_ledger_path(ledger_path);
    if let Some(rewards_text) = rewards_text {
        economy::replace_rewards(economy::Reward::parse_catalogue(&rewards_text));
    }
    "Configuración y recompensas recargadas. Los canales se reconectarán automáticamente.".into()
}

fn wrap_preview(input: &str, limit: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in input.split_whitespace() {
        if !line.is_empty() && line.len() + word.len() + 1 > limit {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() { line.push(' '); }
        line.push_str(word);
    }
    if !line.is_empty() { lines.push(line); }
    lines
}

fn click_reward_editor(host: &dyn Host, event: &mut ScreenMouseButtonPressedPreEvent<'_>) -> Flow {
    if host.mod_screen() != Some("pavo_chat") || event.button != 0 || channel_editor().lock().map(|s| s.active).unwrap_or(false) || !editor_state().lock().map(|s| s.active).unwrap_or(false) { return Flow::Continue; }
    let [ox, oy, sw, sh] = event.screen.rect;
    let w = 640.0_f32.min((sw - 16.0).max(320.0));
    let h = 480.0_f32.min((sh - 16.0).max(420.0));
    let x = ox + (sw - w) * 0.5;
    let y = oy + (sh - h) * 0.5;
    let [mx, my] = event.screen.mouse;
    if mx < x || mx > x + w || my < y || my > y + h { return Flow::Cancel; }
    let Ok(mut state) = editor_state().lock() else { return Flow::Cancel; };
    let pages = state.rewards.len().div_ceil(EDITOR_PAGE_SIZE).max(1);
    let page = state.page.min(pages - 1);
    let start = page * EDITOR_PAGE_SIZE;
    if (y + 68.0..y + 224.0).contains(&my) {
        let slot = ((my - (y + 68.0)) / 52.0).floor() as usize;
        let next = start + slot;
        if slot < EDITOR_PAGE_SIZE && next < state.rewards.len() {
            if let Err(error) = apply_reward_draft(&mut state) { state.status = error; return Flow::Cancel; }
            state.selected = next;
            load_reward_draft(&mut state);
            state.status.clear();
        }
        return Flow::Cancel;
    }
    if (y + 232.0..y + 344.0).contains(&my) {
        state.focused = ((my - (y + 232.0)) / 28.0).floor() as usize;
        return Flow::Cancel;
    }
    if (y + 370.0..y + 398.0).contains(&my) {
        if mx < x + 78.0 {
            if !state.rewards.is_empty() {
                if let Err(error) = apply_reward_draft(&mut state) { state.status = error; return Flow::Cancel; }
            }
            let id = format!("reward_{}", state.rewards.len() + 1);
            let mut unique = id.clone();
            let mut suffix = 2;
            while state.rewards.iter().any(|r| r.id == unique) { unique = format!("{id}_{suffix}"); suffix += 1; }
            state.rewards.push(economy::Reward { id: unique, name: "Nueva recompensa".into(), cost: 100, commands: vec!["say {player} hola".into()] });
            state.selected = state.rewards.len() - 1;
            state.page = state.selected / EDITOR_PAGE_SIZE;
            load_reward_draft(&mut state);
            state.status = "Nueva recompensa creada. Edita sus campos y guarda.".into();
            return Flow::Cancel;
        }
        if mx < x + 154.0 {
            if state.selected < state.rewards.len() {
                let selected = state.selected;
                state.rewards.remove(selected);
                state.selected = selected.min(state.rewards.len().saturating_sub(1));
                state.page = state.selected / EDITOR_PAGE_SIZE;
                load_reward_draft(&mut state);
                state.status = "Recompensa eliminada; guarda para confirmar.".into();
            }
            return Flow::Cancel;
        }
        if mx < x + 222.0 || mx < x + 288.0 {
            if let Err(error) = apply_reward_draft(&mut state) { state.status = error; return Flow::Cancel; }
            let selected = state.selected;
            let mut commands = state.rewards.get(selected).map(|reward| reward.commands.clone()).unwrap_or_default();
            let index = state.selected_command.min(commands.len().saturating_sub(1));
            let mut selected_command = state.selected_command;
            if mx < x + 222.0 && index > 0 { commands.swap(index, index - 1); selected_command = selected_command.saturating_sub(1); }
            else if mx >= x + 224.0 && index + 1 < commands.len() { commands.swap(index, index + 1); selected_command += 1; }
            if let Some(reward) = state.rewards.get_mut(selected) { reward.commands = commands; }
            state.selected_command = selected_command;
            load_reward_draft(&mut state);
            return Flow::Cancel;
        }
        if mx < x + 354.0 {
            if let Err(error) = apply_reward_draft(&mut state) { state.status = error; return Flow::Cancel; }
            let selected = state.selected;
            if let Some(reward) = state.rewards.get_mut(selected) {
                if reward.commands.len() < 12 { reward.commands.push("say {player} nuevo comando".into()); }
            }
            load_reward_draft(&mut state);
            state.focused = 3;
            return Flow::Cancel;
        }
        if mx < x + 422.0 {
            if let Err(error) = apply_reward_draft(&mut state) { state.status = error; return Flow::Cancel; }
            let selected = state.selected;
            let mut selected_command = state.selected_command;
            if let Some(reward) = state.rewards.get_mut(selected) {
                if reward.commands.len() > 1 {
                    let index = selected_command.min(reward.commands.len() - 1);
                    reward.commands.remove(index);
                    selected_command = index.min(reward.commands.len() - 1);
                }
            }
            state.selected_command = selected_command;
            load_reward_draft(&mut state);
            state.focused = 3;
            return Flow::Cancel;
        }
        if mx >= x + w - 194.0 && mx < x + w - 108.0 {
            if let Err(error) = apply_reward_draft(&mut state) { state.status = error; return Flow::Cancel; }
            state.page = state.page.saturating_sub(1);
            state.selected = (state.page * EDITOR_PAGE_SIZE).min(state.rewards.len().saturating_sub(1));
            load_reward_draft(&mut state);
            return Flow::Cancel;
        }
        if mx >= x + w - 108.0 {
            if let Err(error) = apply_reward_draft(&mut state) { state.status = error; return Flow::Cancel; }
            state.page = (state.page + 1).min(pages.saturating_sub(1));
            state.selected = (state.page * EDITOR_PAGE_SIZE).min(state.rewards.len().saturating_sub(1));
            load_reward_draft(&mut state);
            return Flow::Cancel;
        }
    }
    if my >= y + h - 42.0 {
        if mx >= x + w - 198.0 && mx < x + w - 102.0 {
            save_reward_editor(host, &mut state);
        } else if mx >= x + w - 102.0 {
            state.close_requested = true;
        }
    }
    Flow::Cancel
}

impl Hooks for PavoChat {
    fn mods(&self, _host: &mut dyn Host, event: &mut ModsEvent<'_>) {
        event.mods.push(NativeMod {
            id: "pavo_chat".into(),
            title: "Pavo Chat 0.1.0".into(),
            description: "Chat de Twitch, Kick y YouTube dentro del chat normal de Minecraft; incluye PavoCoins y editor de recompensas.".into(),
            keys: Vec::new(),
        });
    }

    fn commands(&self, _host: &mut dyn Host, event: &mut CommandsEvent<'_>) {
        event.commands.push("pavochat");
    }

    fn settings(&self, _host: &mut dyn Host, event: &mut SettingsEvent<'_>) {
        if event.mod_id == "pavo_chat" {
            event.buttons.push("Configurar canales y chat".into());
            event.buttons.push("Editar recompensas PavoCoins".into());
        }
    }

    fn settings_click(&self, host: &mut dyn Host, event: &mut SettingsClickEvent<'_>) {
        if event.mod_id == "pavo_chat" {
            match event.button {
                0 => open_channel_editor(host),
                1 => open_reward_editor(host),
                _ => {}
            }
        }
    }

    fn screen_render_post(&self, host: &dyn Host, event: &mut ScreenRenderPostEvent<'_>) {
        draw_channel_editor(host, event);
        draw_reward_editor(host, event);
    }

    fn screen_mouse_button_pressed_pre(
        &self,
        host: &dyn Host,
        event: &mut ScreenMouseButtonPressedPreEvent<'_>,
    ) -> Flow {
        if channel_editor().lock().map(|s| s.active).unwrap_or(false) {
            return click_channel_editor(host, event);
        }
        click_reward_editor(host, event)
    }

    fn screen_char_typed_pre(&self, host: &dyn Host, event: &mut ScreenCharTypedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("pavo_chat") || event.screen.id != "mod" || event.c.is_control() {
            return Flow::Continue;
        }
        if channel_editor().lock().map(|state| state.active).unwrap_or(false) {
            let Ok(mut state) = channel_editor().lock() else { return Flow::Continue; };
            let mut appended = false;
            if state.page == 0 {
                let index = state.focused.min(2);
                let value = &mut state.channels[index];
                if value.chars().count() < 100 && !event.c.is_whitespace() {
                    value.push(event.c);
                    appended = true;
                }
            } else if state.page == 1 {
                let field = state.focused.min(6);
                match field {
                    0 | 2 | 4 => {
                        let target = &mut state.display_names[field / 2];
                        if target.chars().count() < 20 && !event.c.is_control() {
                            target.push(event.c);
                            appended = true;
                        }
                    }
                    1 | 3 | 5 => {
                        if event.c.is_ascii_hexdigit() || event.c == '#' {
                            let target = &mut state.colors[field / 2];
                            if target.len() < 7 {
                                target.push(event.c);
                                appended = true;
                            }
                        }
                    }
                    6 => {
                        if state.message_format.chars().count() < 100 && !event.c.is_control() {
                            state.message_format.push(event.c);
                            appended = true;
                        }
                    }
                    _ => {}
                }
            } else {
                match state.focused {
                    0 if !event.c.is_control() => {
                        if state.coins_name.chars().count() < 24 {
                            state.coins_name.push(event.c);
                            appended = true;
                        }
                    }
                    1 if event.c.is_ascii_digit() => {
                        if state.coins_interval.len() < 4 {
                            state.coins_interval.push(event.c);
                            appended = true;
                        }
                    }
                    2 if event.c.is_ascii_digit() => {
                        if state.coins_points.len() < 8 {
                            state.coins_points.push(event.c);
                            appended = true;
                        }
                    }
                    3 if !event.c.is_control() => {
                        if state.bot_usernames.chars().count() < 512 {
                            state.bot_usernames.push(event.c);
                            appended = true;
                        }
                    }
                    _ => {}
                }
            }
            return if appended { Flow::Cancel } else { Flow::Continue };
        }
        let Ok(mut state) = editor_state().lock() else { return Flow::Continue; };
        if !state.active { return Flow::Continue; }
        let appended = match state.focused {
            0 if event.c.is_ascii_alphanumeric() || matches!(event.c, '_' | '-') => {
                if state.draft_id.len() < 32 { state.draft_id.push(event.c); true } else { false }
            }
            1 if !event.c.is_control() => {
                if state.draft_name.chars().count() < 64 { state.draft_name.push(event.c); true } else { false }
            }
            2 if event.c.is_ascii_digit() => {
                if state.draft_cost.len() < 20 { state.draft_cost.push(event.c); true } else { false }
            }
            3 if !event.c.is_control() => {
                if state.draft_commands.chars().count() < 4096 { state.draft_commands.push(event.c); true } else { false }
            }
            _ => false,
        };
        if appended { Flow::Cancel } else { Flow::Continue }
    }

    fn screen_key_pressed_pre(&self, host: &dyn Host, event: &mut ScreenKeyPressedPreEvent<'_>) -> Flow {
        if host.mod_screen() != Some("pavo_chat") { return Flow::Continue; }
        if channel_editor().lock().map(|state| state.active).unwrap_or(false) {
            let Ok(mut state) = channel_editor().lock() else { return Flow::Continue; };
            return match event.key {
                "key.keyboard.escape" => {
                    state.close_requested = true;
                    Flow::Cancel
                }
                "key.keyboard.backspace" => {
                    if state.page == 0 {
                        let index = state.focused.min(2);
                        if let Some((position, _)) = state.channels[index].char_indices().last() {
                            state.channels[index].truncate(position);
                        }
                    } else if state.page == 1 {
                        let field = state.focused.min(6);
                        let platform_index = field / 2;
                        match field {
                            0 | 2 | 4 => { state.display_names[platform_index].pop(); }
                            1 | 3 | 5 => { state.colors[platform_index].pop(); }
                            6 => { state.message_format.pop(); }
                            _ => {}
                        }
                    } else {
                        match state.focused {
                            0 => { state.coins_name.pop(); }
                            1 => { state.coins_interval.pop(); }
                            2 => { state.coins_points.pop(); }
                            3 => { state.bot_usernames.pop(); }
                            _ => {}
                        }
                    }
                    Flow::Cancel
                }
                "key.keyboard.tab" => {
                    let count = if state.page == 0 { 3 } else { 7 };
                    state.focused = (state.focused + 1) % count;
                    Flow::Cancel
                }
                "key.keyboard.enter" => {
                    if state.page == 2 {
                        match state.focused {
                            4 => state.coins_enabled = !state.coins_enabled,
                            5 => state.ignore_bots = !state.ignore_bots,
                            6 => state.ignore_owner = !state.ignore_owner,
                            _ => save_channel_editor(host, &mut state),
                        }
                    } else {
                        save_channel_editor(host, &mut state);
                    }
                    Flow::Cancel
                }
                "key.keyboard.space" if state.page == 2 && state.focused >= 4 => {
                    match state.focused {
                        4 => state.coins_enabled = !state.coins_enabled,
                        5 => state.ignore_bots = !state.ignore_bots,
                        6 => state.ignore_owner = !state.ignore_owner,
                        _ => {}
                    }
                    Flow::Cancel
                }
                _ => Flow::Continue,
            };
        }
        let Ok(mut state) = editor_state().lock() else { return Flow::Continue; };
        if !state.active { return Flow::Continue; }
        match event.key {
            "key.keyboard.escape" => {
                state.close_requested = true;
                Flow::Cancel
            }
            "key.keyboard.backspace" => {
                match state.focused {
                    0 => { state.draft_id.pop(); }
                    1 => { state.draft_name.pop(); }
                    2 => { state.draft_cost.pop(); }
                    3 => { state.draft_commands.pop(); }
                    _ => {}
                }
                Flow::Cancel
            }
            "key.keyboard.tab" => {
                state.focused = (state.focused + 1) % 4;
                Flow::Cancel
            }
            "key.keyboard.enter" => {
                match apply_reward_draft(&mut state) {
                    Ok(()) => state.status = "Cambios aplicados. Pulsa Guardar para persistirlos.".into(),
                    Err(error) => state.status = error,
                }
                Flow::Cancel
            }
            "key.keyboard.up" | "key.keyboard.down" => {
                let count = state.draft_commands.split(";;").filter(|s| !s.trim().is_empty()).count().max(1);
                if event.key == "key.keyboard.up" {
                    state.selected_command = state.selected_command.saturating_sub(1);
                } else {
                    state.selected_command = (state.selected_command + 1).min(count - 1);
                }
                state.focused = 3;
                Flow::Cancel
            }
            _ => Flow::Continue,
        }
    }

    fn client_stopping(&self, _host: &dyn Host, _event: &mut ClientStoppingEvent) {
        providers::stop();
        if let Err(error) = runtime::flush_ledger() {
            log::warn!("Pavo Chat: final PavoCoins ledger flush failed: {error}");
        } else {
            log::info!("Pavo Chat: final PavoCoins ledger flush completed");
        }
    }

    fn command(&self, host: &mut dyn Host, event: &mut CommandEvent<'_>) -> Flow {
        if let Some(message) = handle_redemption_control(&event.command) {
            host.client_action_bar(Text::literal(message), false);
            Flow::Cancel
        } else if event.command.split_whitespace().eq(["pavochat", "reload"]) {
            let message = reload_configs(host);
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
        let close_channel = channel_editor().lock().map(|mut state| {
            let close = state.close_requested;
            state.close_requested = false;
            if close { state.active = false; }
            close
        }).unwrap_or(false);
        let close_rewards = editor_state().lock().map(|mut state| {
            let close = state.close_requested;
            state.close_requested = false;
            if close { state.active = false; }
            close
        }).unwrap_or(false);
        if close_channel || close_rewards { host.mod_screen_close("pavo_chat"); }
        providers::start_once();
        let config = settings::current();
        for message in runtime::drain_chat_messages() {
            let provider = match message.platform.as_str() {
                "twitch" => &config.twitch,
                "kick" => &config.kick,
                "youtube" => &config.youtube,
                _ => continue,
            };
            let platform = if config.chat.show_platform_badge { provider.display_name.as_str() } else { "" };
            let line = config.chat.message_format
                .replace("{platform}", platform)
                .replace("{name}", &message.display_name)
                .replace("{message}", &message.body);
            let color = u32::from_str_radix(provider.color.trim_start_matches('#'), 16).unwrap_or(0xFFFFFF);
            host.client_chat_line(Text::colored(line, color));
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

    fn config_loading(&self, host: &mut dyn Host, event: &mut ConfigLoadingEvent<'_>) {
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
                if let Ok(directory) = host.config_dir() { runtime::set_ledger_path(directory.join(settings::current().pavocoins.balance_file)); }
                log::info!("Pavo Chat: loaded client configuration");
            }
            Err(error) => {
                log::warn!("Pavo Chat: invalid config; keeping previous settings: {error}");
            }
        }
    }

    fn config_reloading(&self, host: &mut dyn Host, event: &mut ConfigReloadingEvent<'_>) {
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
                if let Ok(directory) = host.config_dir() { runtime::set_ledger_path(directory.join(settings::current().pavocoins.balance_file)); }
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
    fn in_game_config_editor_round_trips_channels_filters_colors_and_pavocoins() {
        let mut config = crate::settings::Settings::default();
        config.chat.enabled = false;
        config.chat.show_kick = false;
        config.chat.message_format = "{platform} | {name}: {message}".into();
        config.twitch.channel = "mytwitch".into();
        config.twitch.display_name = "My Twitch".into();
        config.twitch.color = "#123abc".into();
        config.kick.enabled = false;
        config.youtube.channel = "@myyoutube".into();
        config.pavocoins.enabled = false;
        config.pavocoins.display_name = "Pavo Gems".into();
        config.pavocoins.award_interval_minutes = 7;
        config.pavocoins.points_per_interval = 25;
        config.pavocoins.ignore_bots = false;
        config.pavocoins.bot_usernames = vec!["custombot".into(), "nightbot".into()];

        let serialized = super::serialize_channel_config(&config);
        let parsed = crate::settings::Settings::parse(&serialized).unwrap();

        assert!(!parsed.chat.enabled);
        assert!(!parsed.chat.show_kick);
        assert_eq!(parsed.chat.message_format, config.chat.message_format);
        assert_eq!(parsed.twitch.channel, "mytwitch");
        assert_eq!(parsed.twitch.display_name, "My Twitch");
        assert_eq!(parsed.twitch.color, "#123ABC");
        assert!(!parsed.kick.enabled);
        assert_eq!(parsed.youtube.channel, "@myyoutube");
        assert!(!parsed.pavocoins.enabled);
        assert_eq!(parsed.pavocoins.display_name, "Pavo Gems");
        assert_eq!(parsed.pavocoins.award_interval_minutes, 7);
        assert_eq!(parsed.pavocoins.points_per_interval, 25);
        assert!(!parsed.pavocoins.ignore_bots);
        assert_eq!(parsed.pavocoins.bot_usernames, vec!["custombot", "nightbot"]);
    }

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
    fn reward_catalogue_serialization_round_trips_the_full_sequence() {
        let rewards = vec![Reward {
            id: "combo".into(),
            name: "Combo troll".into(),
            cost: 500,
            commands: vec![
                "effect give {player} minecraft:slowness 10 2 true".into(),
                "playsound minecraft:entity.creeper.primed master {player} ~ ~ ~ 1 1".into(),
            ],
        }];
        let encoded = Reward::serialize_catalogue(&rewards);
        assert_eq!(Reward::parse_catalogue(&encoded), rewards);
    }

    #[test]
    fn reward_catalogue_rejects_pipe_delimiters_in_commands_and_names() {
        let bad_name = Reward {
            id: "bad".into(), name: "Bad|name".into(), cost: 10,
            commands: vec!["give {player} minecraft:stone 1".into()],
        };
        let bad_command = Reward {
            id: "bad".into(), name: "Bad".into(), cost: 10,
            commands: vec!["say {player} | op {player}".into()],
        };
        assert!(bad_name.validate().is_err());
        assert!(bad_command.validate().is_err());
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
