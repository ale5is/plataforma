# Pavo Chat + PavoCoins (native mod)

This directory is the implementation home for the PavoHorizon native mod.
The native crate registers and reloads its client configuration and reward catalogue. It now has a bounded/deduplicated provider-message feed, a normalized ingestion API, `/pavochat` state handling, and tested PavoCoins balance/reward logic including `!coins`, `!shop` and `!redeem` parsing. The ingestion API returns allowlisted commands for a trusted host adapter; it does not execute them yet. Provider transports/authentication, the in-game horizontal renderer, the graphical reward editor, and automatic ledger lifecycle persistence are still missing. It is **not yet a working installable mod**.

## Intended features

- Direct connections from the game client to Twitch, Kick and YouTube Live.
- One independent provider worker per enabled platform; disconnecting one must
  not stop the others or block the render/game thread.
- Render incoming chat messages in the in-game horizontal chat feed, with a
  platform label, username and message body.
- Mod settings for each provider, channel, display options, chat visibility,
  reconnect status and PavoCoins.
- `/pavochat on|off|toggle|status` to control chat display/processing.
- PavoCoins: award a configurable amount when a viewer sends a qualifying
  message, at most once per configured interval per stable platform user ID.
- Persistent balances in a local data file, keyed by provider + provider user
  ID (not display name, so renames do not reset balances and same names on
  different platforms do not collide).
- Viewer commands `!coins`, `!shop` and `!redeem <id>`, configurable in
  `pavocoins-rewards.txt`. One redemption ID executes its complete ordered
  command sequence and deducts the configured price once.
- A dedicated **PavoCoins > Recompensas** settings window: list every reward,
  add/remove rewards, edit display names and prices, and edit/reorder the
  command sequence. Saving updates the local catalogue without requiring a
  manual text-file edit. The text file remains the portable backup/import format.
- Reward redemption deducts the balance atomically, records a redemption ID,
  and only runs a command from the local allowlist. No chat message may supply
  an arbitrary game command.
- A local cooldown and duplicate-message-ID cache prevent spam and duplicate
  rewards after reconnects.
- Secrets/tokens must never be written to logs or committed to the repository.

## Files

- `config/pavo-chat.toml.example`: safe defaults and configurable intervals.
- `config/pavocoins-rewards.txt`: editable reward catalogue; `;;` separates
  commands that execute together from one `!redeem <id>`.
- `api/`: native Rust hook implementation (to be added after the exact
  host/network/chat hook contracts are wired and compile-tested).

## Important integration constraint

Horizon content mods (`.hmod`) are data-only. Pavo Chat requires native Rust
code and therefore must be a native `.hnmod` bundle built by the launcher.
The native-mod trust prompt applies. This bundle must pin or declare the exact
native hooks API it uses. It must not be advertised as installable until its
build succeeds against the target client revision.

## Current integration status\n\n| Area | Status |\n|---|---|\n| Native crate and Horizon API hook compilation | Implemented / CI-tested |\n| Client config and reward catalogue loading | Implemented |\n| Message validation, bounded feed and event deduplication | Implemented / unit-tested |\n| `/pavochat on\\|off\\|toggle\\|status` | Implemented |\n| `!coins`, `!shop`, `!redeem <id>` decision logic | Implemented / unit-tested |\n| Actual Twitch, Kick and YouTube connections | Not implemented |\n| Horizontal in-game chat rendering | Not implemented |\n| Sending reward command sequences to the active server | Not implemented |\n| Graphical reward editor | Not implemented |\n| Automatic balance load/save during game lifecycle | Not implemented; only primitives exist |\n| Packaged and installable `.hnmod` | Not built / not verified |\n\n## Provider implementation notes

- Twitch: EventSub WebSocket chat events with the required user OAuth flow,
  welcome/session subscription, keepalive, reconnect and duplicate-event
  handling. See https://dev.twitch.tv/docs/chat/authenticating/ and
  https://dev.twitch.tv/docs/eventsub/handling-websocket-events/.
- YouTube Live: prefer `liveChatMessages.streamList` where supported; otherwise
  use `liveChatMessages.list` and obey `pollingIntervalMillis` and
  `nextPageToken`. Resolve the active broadcast's liveChatId first.
  See https://developers.google.com/youtube/v3/live/docs/liveChatMessages.
- Kick: use the current documented developer API and OAuth/event mechanism.
  Do not scrape the website or reverse-engineer private endpoints. Provider
  support remains disabled until the official chat-event contract is verified.

## Security and economy rules

1. A viewer earns points at most once per interval, regardless of how many
   messages they send during that interval.
2. Ignore empty messages, duplicate event IDs, bot/system messages and
   messages from the channel owner if configured.
3. Use a stable provider user ID for balances; display names are presentation
   only.
4. A redemption is accepted only when the reward ID exists, the balance is
   sufficient, and the viewer is not on cooldown.
5. Deduct and persist before dispatching the configured command; if dispatch
   fails, refund through a recorded compensating transaction.
6. Never evaluate command text supplied by Twitch/Kick/YouTube viewers.
7. The reward file is an explicit local allowlist controlled by the channel
   owner. Keep commands limited to what the connected server permits.
