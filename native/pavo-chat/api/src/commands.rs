use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Handles only Pavo Chat's own command. Returns false for unrelated commands.
pub fn handle(input: &str) -> Option<String> {
    let mut parts = input.split_whitespace();
    if parts.next() != Some("pavochat") {
        return None;
    }

    let action = parts.next().unwrap_or("status");
    let has_extra = parts.next().is_some();
    if has_extra {
        return Some("Uso: /pavochat <on|off|toggle|status>".into());
    }

    match action {
        "on" => ENABLED.store(true, Ordering::Relaxed),
        "off" => ENABLED.store(false, Ordering::Relaxed),
        "toggle" => {
            ENABLED.fetch_xor(true, Ordering::Relaxed);
        }
        "status" => {}
        _ => log::info!("Pavo Chat: usage /pavochat <on|off|toggle|status>"),
    }
    let state = if enabled() { "activado" } else { "desactivado" };
    match action {
        "unknown" => Some("Uso: /pavochat <on|off|toggle|status>".into()),
        _ => Some(format!("Pavo Chat: {state}")),
    }
}

#[cfg(test)]
mod tests {
    use super::{enabled, handle};
    use std::sync::atomic::Ordering;

    #[test]
    fn command_changes_only_pavo_chat_state() {
        super::ENABLED.store(true, Ordering::Relaxed);
        assert!(handle("say hello").is_none());
        assert_eq!(handle("pavochat off").as_deref(), Some("Pavo Chat: desactivado"));
        assert!(!enabled());
        assert_eq!(handle("pavochat on").as_deref(), Some("Pavo Chat: activado"));
        assert!(enabled());
        assert_eq!(handle("pavochat toggle").as_deref(), Some("Pavo Chat: desactivado"));
        assert!(!enabled());
        assert_eq!(handle("pavochat status").as_deref(), Some("Pavo Chat: desactivado"));
        assert!(!enabled());
        assert!(handle("pavochat unknown").is_some());
        assert!(!enabled());
    }

    #[test]
    fn command_defaults_to_status_and_rejects_extra_arguments() {
        super::ENABLED.store(false, Ordering::Relaxed);
        assert!(handle("pavochat").is_some());
        assert!(!enabled());
        assert!(handle("pavochat on extra").is_some());
        assert!(!enabled());
    }
}
