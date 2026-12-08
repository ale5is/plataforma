# Pavo Chat + PavoCoins (native mod)

This is the native Rust implementation for the PavoHorizon Pavo Chat mod.
The current branch connects PavoTTS Native to the PavoHorizon client. PavoTTS
continues to own the existing Twitch, Kick and YouTube connections; this mod
does not duplicate those providers. It accepts newline-delimited JSON over
loopback TCP (127.0.0.1:38642) and inserts accepted messages into Horizon's
actual chat history. The mod does not provide TTS, a floating bubble, a
horizontal ticker or a separate chat HUD.

The branch still needs a final native bundle build and in-game installation
test before it can be called installable. PavoCoins reward command dispatch and
the graphical reward editor are separate unfinished work.

## Implemented

- Native Horizon hook crate pinned to the tested Horizon API revision.
- Client settings and reward catalogue registration/reload.
- /pavochat on|off|toggle|status with action-bar feedback.
- Validated message model and bounded event-deduplicated feed.
- Public runtime::ingest entry point for trusted provider adapters.
- PavoTTS Native forwarding from its existing Twitch, Kick and YouTube
  message pipeline to the local PavoHorizon bridge.
- A loopback TCP receiver that supports multiple newline-delimited messages
  per connection, rejects non-loopback peers and bounds each JSON frame.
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
- Two-phase redemption API: reserve commands without charging, then call
  runtime::complete_redemption only after the host confirms every server command
  succeeded; call runtime::cancel_redemption on failure.
- Automatic PavoCoins ledger load on first accepted provider event and atomic
  save after each interval award or successful redemption. The filename is
  configurable as a safe local filename in the client config.
- Explicit runtime::load_ledger(path) and runtime::save_ledger(path) APIs remain
  available for hosts that manage their own lifecycle.
- CI runs the unit tests and an optimized native-library build.

## Not implemented yet

| Area | Status |
|---|---|
| Twitch message ingestion | Reused from PavoTTS Native |
| YouTube Live message ingestion | Reused from PavoTTS Native |
| Kick message ingestion | Reused from PavoTTS Native |
| PavoTTS-to-game loopback bridge | Implemented; CI validation pending |
| Normal in-game chat history insertion | Implemented |
| Dispatching reward command sequences to active server | Pending |
| Automatic ledger load and save after awards/redemptions | Implemented |
| Final shutdown flush | Pending (balances are already saved on each change) |
| Graphical reward editor (add/edit/delete/reorder/price) | Pending |
| .hnmod packaging and in-game install test | Pending |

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

- Twitch: use documented EventSub WebSocket with user OAuth and
  user:read:chat; handle welcome/session subscription, keepalive, reconnect
  and duplicate IDs. Documentation:
  https://dev.twitch.tv/docs/chat/authenticating/
- YouTube Live: resolve the active broadcast's liveChatId and use
  liveChatMessages.streamList where available, or list polling while
  respecting pollingIntervalMillis and nextPageToken:
  https://developers.google.com/youtube/v3/live/docs/liveChatMessages
- Kick: its documented chat event delivery uses a publicly reachable webhook.
  A local-only game client cannot receive that event directly; a public relay
  with authenticated webhook verification is required. Do not scrape the site
  or use private endpoints:
  https://github.com/KickEngineering/KickDevDocs

## Security rules

1. Provider adapters must authenticate events before calling runtime::ingest.
2. Never write OAuth tokens or API keys to logs or repository files.
3. Keep balances keyed by provider + immutable provider user ID, never display
   name.
4. Deduplicate provider event IDs and award points no more than once per
   configured interval.
5. Ignore bot and channel-owner awards when configured.
6. Execute only owner-defined reward commands; never evaluate viewer-provided
   command text.
7. Charge only after the host confirms the complete command sequence succeeded;
   cancel the reservation without charging if dispatch fails.
8. Do not advertise this mod as installable until a native .hnmod bundle is
   built against the target client and verified in-game.
