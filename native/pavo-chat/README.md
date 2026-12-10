# Pavo Chat + PavoCoins (native mod)

This is the native Rust implementation for the PavoHorizon Pavo Chat mod.
All three chat transports run directly inside the native PavoHorizon mod.
The mod connects to Twitch, Kick and YouTube without an external chat bridge
or local relay. Provider workers run off the render thread and receive a stop
signal during client shutdown. Received messages are inserted into Horizon's actual
chat history. The mod does not provide TTS, a floating bubble, a horizontal
ticker or a separate chat HUD.

The native source bundle is built as a registry-format .hnmod by
`tools/package_pavo_chat_hnmod.py` and validated with Horizon's registry
reader in CI. A successful CI artifact is still not proof of an in-game
installation or live provider connectivity.

## Implemented

- Native Horizon hook crate pinned to the tested Horizon API revision.
- Client settings and reward catalogue registration/reload.
- Pavo Chat is registered in Options > Mods with an in-game configuration screen:
  channel names/URLs, independent connect and display filters, global chat,
  platform labels, per-platform colors, message format, message limit and
  PavoCoins name/interval/points, bot exclusions and comma-separated bot-name list are editable and saved to the
  mod's client TOML.
- The PavoCoins editor supports creating, editing and deleting rewards,
  changing IDs/names/prices, adding/removing commands, and reordering commands
  in a reward sequence. The catalogue is saved to
  config/pavo-chat/pavocoins-rewards.txt; commands are validated before save.
- `/pavochat on|off|toggle|status|reload` with action-bar feedback. `reload` rereads the client config and, when present, the reward catalogue; provider loops reconnect when channel values change.
- Twitch, Kick and YouTube channels are configurable both in Options > Mods > Pavo Chat and in the mod's own `config/pavo_chat-client.toml` under `[twitch]`, `[kick]` and `[youtube]`. Horizon creates the file on first launch and watches it for changes. Each provider has an editable display name and hex color; `[chat].message_format` accepts `{platform}`, `{name}` and `{message}`.
- Validated message model and bounded event-deduplicated feed.
- Native Twitch IRC-over-WebSocket reader with PING/PONG handling, display
  names, provider user IDs and message-event IDs.
- Native Kick public chatroom discovery and Pusher WebSocket reader using
  Kick's public channel transport.
- Native YouTube live-page discovery and InnerTube live-chat continuation
  polling, with baseline suppression and event-ID deduplication.
- Provider reconnect loops, live channel updates and a shutdown stop signal.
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
- Automatic PavoCoins ledger load from the Horizon config directory, atomic
  save after each interval award or confirmed redemption, and a guarded final
  flush on client shutdown. A corrupt existing ledger is never overwritten.
  The filename remains configurable as a safe local filename.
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
| Normal in-game chat history insertion | Implemented |
| Dispatching reward command sequences to active server | Client submission implemented; remote server execution cannot be acknowledged by the client API, so streamer confirmation is required |
| Automatic ledger load and save after awards/redemptions | Implemented |
| Final shutdown flush | Implemented with a guarded client-stopping hook; corrupt ledgers are left untouched |
| Graphical reward editor | Create/edit/delete rewards, edit fields and command sequences, add/remove/reorder commands, change prices, and save catalogue implemented in source; final CI and in-game verification pending |
| In-game configuration | Channels, connect/display filters, labels, colors, message format, message limit and PavoCoins settings implemented in Options > Mods; final CI and in-game verification pending |
| .hnmod packaging | CI packager, registry-reader validation and SHA-256 artifact upload implemented |
| In-game install and live provider test | Pending |

## Files

- config/pavo-chat.toml.example: safe default configuration, including channel names, display labels, colors and message format.
- config/pavocoins-rewards.txt: editable catalogue; ;; separates commands
  in one reward.
- api/src/chat.rs: validated message model and bounded feed.
- api/src/commands.rs: local /pavochat state command.
- api/src/economy.rs: rewards, balance ledger, validation and persistence.
- api/src/runtime.rs: normalized event ingestion, viewer commands, filtered
  message snapshots, pending chat queue, two-phase redemption and ledger APIs.
- api/src/lib.rs: native Horizon hook registration, in-game configuration/reward editors and config handling.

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
  requires a publicly reachable callback. This native client uses Kick's
  public Pusher channel transport instead of a webhook relay; that endpoint
  is undocumented and may change:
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
