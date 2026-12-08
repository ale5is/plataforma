# Pavo Chat + PavoCoins (native mod)

This is the native Rust implementation for the PavoHorizon Pavo Chat mod.
All three chat transports now run inside the native PavoHorizon mod. The mod
connects directly to Twitch, Kick and YouTube; PavoTTS Native and any local
relay are not required. Received messages are inserted into Horizon's actual
chat history. The mod does not provide TTS, a floating bubble, a horizontal
ticker or a separate chat HUD.

The native source bundle is built as a registry-format .hnmod by
`tools/package_pavo_chat_hnmod.py` and validated with Horizon's registry
reader in CI. A successful CI artifact is still not proof of an in-game
installation or live provider connectivity.

## Implemented

- Native Horizon hook crate pinned to the tested Horizon API revision.
- Client settings and reward catalogue registration/reload.
- Pavo Chat is registered in Options > Mods with its own settings page and an
  in-game PavoCoins editor: browse reward entries, inspect their command
  sequences, adjust prices in steps, and save the catalogue back to
  config/pavo-chat/pavocoins-rewards.txt. Command sequences themselves remain
  editable in that file.
- /pavochat on|off|toggle|status with action-bar feedback.
- Validated message model and bounded event-deduplicated feed.
- Native Twitch IRC-over-WebSocket reader with PING/PONG handling, display
  names, provider user IDs and message-event IDs.
- Native Kick public chatroom discovery and Pusher WebSocket reader, following
  the same direct-channel transport used by PavoTTS Native.
- Native YouTube live-page discovery and InnerTube live-chat continuation
  polling, with baseline suppression and event-ID deduplication.
- Provider reconnect loops and configurable channel names.
- Public runtime::ingest entry point for the native provider adapters.
- Pending messages are drained on the client render thread and inserted with
  Horizon's native chat-line helper. They use the game's actual chat history,
  wrapping, scrollback, fading, focused chat screen and chat logging; no
  separate HUD, horizontal overlay, floating bubble or TTS is added by the mod.
- Provider enable/disable checks and independent display filters.
- PavoCoins balances keyed by provider + stable provider user ID.
- Configurable interval awards, bot/owner exclusions, and !coins, !shop,
  !redeem <id> decision logic.
- Reward catalogue validation and ordered command sequences. Viewer input
  selects only a reward ID; it cannot inject commands.
- Reward dispatch sends only owner-configured command sequences through the
  game chat. The client API confirms that the commands were submitted, not that
  the remote server executed them. The streamer must inspect the server result
  and use /pavochat confirm to charge the viewer, or /pavochat cancel to release
  the reservation without charging. Only one reward can await confirmation.
- Automatic PavoCoins ledger load on first accepted provider event and atomic
  save after each interval award or successful redemption. The filename is
  configurable as a safe local filename in the client config.
- Explicit runtime::load_ledger(path) and runtime::save_ledger(path) APIs remain
  available for hosts that manage their own lifecycle.
- CI runs unit tests, an optimized native-library build, creates a source-only
  .hnmod with the exact Horizon, horizon-mixins and hook API pins, validates it
  with Horizon's native bundle reader, and uploads the artifact plus SHA-256.

## Not implemented yet

| Area | Status |
|---|---|
| Twitch chat connection | Native anonymous IRC-over-WebSocket; may be limited by Twitch |
| YouTube Live chat connection | Native public live-page/InnerTube polling |
| Kick chat connection | Native public chatroom/Pusher transport; undocumented endpoint |
| External PavoTTS bridge | Removed; not required |
| Normal in-game chat history insertion | Implemented |
| Dispatching reward command sequences to active server | Client submission implemented; remote server execution cannot be acknowledged by the client API, so streamer confirmation is required |
| Automatic ledger load and save after awards/redemptions | Implemented |
| Final shutdown flush | Pending (balances are already saved on each change) |
| Graphical reward editor | Price browsing and adjustment implemented in Options > Mods; command text and add/remove/reorder remain in the catalogue file |
| .hnmod packaging | CI packager, registry-reader validation and SHA-256 artifact upload implemented |
| In-game install and live provider test | Pending |

## Files

- config/pavo-chat.toml.example: safe default configuration.
- config/pavocoins-rewards.txt: editable catalogue; ;; separates commands
  in one reward.
- api/src/chat.rs: validated message model and bounded feed.
- api/src/commands.rs: local /pavochat state command.
- api/src/economy.rs: rewards, balance ledger, validation and persistence.
- api/src/runtime.rs: normalized event ingestion, viewer commands, filtered
  message snapshots, pending chat queue, two-phase redemption and ledger APIs.
- api/src/lib.rs: native Horizon hook registration and config handling.

## Provider architecture requirements

- Twitch's anonymous IRC endpoint is a compatibility transport, not the
  documented EventSub API. For guaranteed access and private/restricted chats,
  use a user access token with user:read:chat and EventSub WebSockets:
  https://dev.twitch.tv/docs/chat/authenticating/
- YouTube's InnerTube web endpoints are undocumented and may change. The
  official API alternative is liveChatMessages.streamList or list, with an
  API key/OAuth token and a liveChatId:
  https://developers.google.com/youtube/data/reference/rest/v3/liveChatMessages/streamList
- Kick's documented Events API delivers chat.message.sent by webhook and
  requires a publicly reachable callback. This native client currently mirrors
  PavoTTS Native's public Pusher channel transport instead of requiring an
  external relay; that endpoint is undocumented and may change:
  https://github.com/KickEngineering/KickDevDocs

## Security rules

1. Never write access tokens or API keys to logs or repository files.
2. Keep balances keyed by provider + stable provider user ID where the source
   exposes one; never use display name when a stable ID is available.
3. Deduplicate provider event IDs and award points no more than once per
   configured interval.
4. Ignore bots and channel owners when configured. Twitch broadcaster badges/room IDs, Kick sender role flags, and YouTube owner badges are recognized. Bot exclusion also matches the editable `bot_usernames` list (common bot defaults included), because some providers do not mark bots in their message payloads.
5. Execute only owner-defined reward commands; never evaluate viewer-provided
   command text.
6. The client cannot confirm remote command execution. Charge only after the
   streamer manually verifies the server result and uses /pavochat confirm;
   /pavochat cancel releases the pending reservation without charging.
7. Do not advertise this mod as installable until a native .hnmod bundle is
   built against the target client and verified in-game.
