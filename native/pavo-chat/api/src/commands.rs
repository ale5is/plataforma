use std::sync::atomic::{AtomicBool, Ordering};

static ENABLED: AtomicBool = AtomicBool::new(true);

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// Handles only Pavo Chat's own command. Returns false for unrelated commands.
pub fn handle(input: &str) -> bool {
    let mut parts = input.split_whitespace();
    if parts.next() != Some("pavochat") {
        return false;
    }

    let action = parts.next().unwrap_or("status");
    let has_extra = parts.next().is_some();
    if has_extra {
        log::info!("Pavo Chat: usage /pavochat <on|off|toggle|status>");
        return true;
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
    log::info!(
        "Pavo Chat: {}",
        if enabled() { "enabled" } else { "disabled" }
    );
    true
}

#[cfg(test)]
mod tests {
    use super::{enabled, handle};
    use std::sync::atomic::Ordering;

    #[test]
    fn command_changes_only_pavo_chat_state() {
        super::ENABLED.store(true, Ordering::Relaxed);
        assert!(!handle("say hello"));
        assert!(handle("pavochat off"));
        assert!(!enabled());
        assert!(handle("pavochat on"));
        assert!(enabled());
        assert!(handle("pavochat toggle"));
        assert!(!enabled());
        assert!(handle("pavochat status"));
        assert!(!enabled());
        assert!(handle("pavochat unknown"));
        assert!(!enabled());
    }

    #[test]
    fn command_defaults_to_status_and_rejects_extra_arguments() {
        super::ENABLED.store(false, Ordering::Relaxed);
        assert!(handle("pavochat"));
        assert!(!enabled());
        assert!(handle("pavochat on extra"));
        assert!(!enabled());
    }
}
