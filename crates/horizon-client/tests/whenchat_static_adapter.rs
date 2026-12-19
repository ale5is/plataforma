//! Compile the reviewed WhenChat source adapter against Pavo's actual public Hooks API.

pub mod mod_api {
    pub use horizon_client::mod_api::Host as ClientHost;
    pub use horizon_client::mod_api::{ClientChatReceivedEvent, Flow, Hooks, Text};
}

#[path = "whenchat_static_adapter/mod.rs"]
mod whenchat;

#[test]
fn official_whenchat_source_implements_pavo_static_hooks() {
    let hooks: Box<dyn horizon_client::mod_api::Hooks> = whenchat::hooks();
    let _ = hooks;
}
