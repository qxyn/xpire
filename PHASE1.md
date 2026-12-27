# xpire phase 1

Personal fork of Yapfast (GPL-3.0, upstream notices kept), carrying
doiksub/lustx-patches features as native toggles. Built from upstream
main `d984af7c0` (version 0.5.1 in Cargo.toml, plus the new plugin
system). Branch `xpire-phase1`. Nothing pushed, no public repo:
personal until working.

Settings live in **Settings → xpire**. Defaults: silent typing off
(typing shown), keep deleted off, fake suite off, clean links on
(upstream default), retention cap 500 per conversation.

## What phase 1 actually took

Upstream main moved after the audit. Three of the five features
already existed in some form, so phase 1 is mostly surfacing and
ungating rather than building from scratch:

| Feature | State | How it works |
|---|---|---|
| Silent typing | Already upstream | `share_typing` pref gates the typing command in the window's effect loop (`crates/yapfast-iced/src/client.rs`). The xpire page exposes it as "Silent typing", inverted. Same switch as Messages. |
| Clean links | Already upstream, one guard added | `strip_tracking` pref, send-path transform in `crates/yapfast-core/src/links.rs` (`without_tracking`), tracker list as data, signed/expiring parameters never listed. xpire added: links quoted in code spans/fences go as written. |
| Keep deleted messages | Existed plugin-gated, ungated | A plugin with `messages.retain` already got tombstones. Retention moved out of the plugin module (`crates/yapfast-core/src/retention.rs`); xpire's setting uses the same merge with its own store at `<data>/xpire-retained/`, its own cap, edit history captured when a body changes under the same item (shown as "before: …" under the message, kept in the tombstone across restarts), and "Hide this deleted message" forgets a row for good. |
| Fake suite | New | Fake message/system message rows, fake edit (message right-click menu), fake typing and fake DM (xpire settings page buttons), clear-all. Fake reaction was removed 2026-12-27 at the user's call: it was a screenshot-troll feature and xpire does not look like stock Discord. Rows are marked `local` in the model, held in memory only, merged after the backend timeline. Never sent, never in the encrypted cache, never in search (search is Discord-API only), gone on restart. |
| Pin DMs | Already upstream, parity confirmed | Local pin from the DM menu, first-pinned-first ordering, persisted in `layout.json`. Discord Favorites is the separate synced thing. No code change. |

Rebrand: app id `io.github.qxyn.xpire`, own data folder (fresh
login; Yapfast's data untouched), window/tray/notification names,
desktop entry, placeholder red-x icon, binary named `xpire`, update
checks pointed at `qxyn/xpire` releases (which don't exist) so xpire
can never update itself into upstream Yapfast. Crate names inside
stay `yapfast-*`; only the package/binary renamed.

Phase 1.5 (2026-12-27): full visual rebrand. Every user-facing
"Yapfast" string is now "xpire" — UI text, translations (all 18
catalogs, brand swapped in msgid and msgstr so translations
survived), theme family and default theme name, login/about/
settings, notifications, tray id, autostart entry, update and
crash dialogs, Linux metainfo/desktop (io.github.qxyn.xpire),
Windows installer display names, and the .ico regenerated from
the red-x icon. About links point at github.com/qxyn/xpire;
the upstream website/Discord links are gone. Deliberately left:
internal crate/helper names (`yapfast-*`, `yapfast-plugins`),
code comments and docs, README/LICENSE attribution, the
`Software\Yapfast` registry backup key and `yapfast:` link
scheme (compat), the plugin marketplace registry and keyring
guide URLs (functional upstream resources), and the Windows
AppId GUID. `--version` no longer says "(Yapfast base)".

Keep-deleted fix (2026-12-27): the retention merge flagged every
row absent from a newly arriving timeline, so a sent message's
pending row (`n:<nonce>`, replaced by its echo as `d:<id>`) stayed
behind as a red "deleted" twin — every sent message looked deleted,
and any window move could do the same to live rows. A row is now
flagged only when the backend reports the deletion: the timeline
event carries items deleted since the last one (Discord gateway
delete/bulk delete, or this account's own delete finishing; Matrix
redactions arrive flagged in place). Absence alone deletes nothing.
False tombstones already in the retained stores clear themselves:
saved pending rows are forgotten on the next arrival, and a saved
row seen live again is forgotten for good. Trade-off: a message
deleted while its channel was closed and never seen deleted just
goes, instead of tombstoning on reopen.

## Upstream's plugin system (new since the audit)

QuickJS plugins in a separate helper process (`yapfast-plugins`,
ships beside the binary), permission-gated, with hooks modelled on
Vencord plugins. It already covers retain-deleted, typing and
send-path transforms for plugins. Phase 1 did not build on it: the
features are native toggles, which work with plugins off and don't
depend on a plugin staying installed. For later phases it changes
the math for the 117 easy ports: many could be xpire-bundled
plugins instead of fork patches, at the cost of the helper process
and permission prompts. Decide per feature in phase 2.

## Known limits

- Keep deleted only keeps messages xpire has seen in the open
  conversation (plus the newest cached page on reopen). A message
  deleted in a channel never opened is gone. Attachments/embeds of
  a tombstone show in-session; after restart only author, body,
  edit history and time persist.
- Kept-deleted files are plaintext JSON in the data folder, same as
  upstream's plugin retention. The message cache itself stays sealed.
- Edit history is captured only while keep-deleted is on and the
  conversation is open; at most 10 earlier bodies per message.
- Tombstones stay through later arrivals: a second deletion or an
  unrelated timeline refresh does not clear an earlier tombstone
  (fixed 2026-12-27; `retention::keep` used to drop already-flagged
  rows, and the on-disk restore only re-added them inside the
  arriving window, so they flickered and vanished).
- Fake edit appends a zero-width space to the local copy and sets
  the edited marker, so it looks edited with no visible change,
  matching the lustx/doiksub behaviour. It toggles off from the
  same menu row and is never sent.
  Fake typing sends a real typing notice for the open room that
  bypasses silent typing, so others see you typing for about ten
  seconds per press; real typing packets stay withheld while silent
  typing is on. The two are not exclusive. Fake DM needs at least
  one real DM in the list to copy its shape; opening it shows an
  empty conversation, sending there does
  nothing useful. Fakes anchor under the message they were made on;
  if that message leaves the loaded window, they collect at the end.
- The aside/thread timeline does not get retention or fakes
  (upstream limitation, kept).
- Build is the `fast` profile (optimized, no LTO), stripped for the
  tarball. Bigger and slightly slower to start than a release build;
  CPU rendering is still the default, which is what the OptiPlex wants.

## Verified on this VM

- Toolchain: rustup, Rust 1.100.1 (pinned), clang-23, apt build deps
  (nasm, protobuf-compiler, libclang-dev, libpulse-dev, alsa/xkb/
  wayland/dbus dev). No Nix. VM glibc 2.39, same as Zorin OS 18.
- `cargo check --profile fast -p yapfast-core -p yapfast-iced` passes
  (2 pre-existing warnings in untouched files).
- Full `cargo build --locked --profile fast` succeeds and produces
  `xpire` + `yapfast-plugins`; stripped copies are in the tarball
  in `dist/`. First link failed on missing libpulse dev symlinks
  (runtime libs only on this VM); fixed with `libpulse.so` /
  `libpulse-simple.so` symlinks to the runtime `.so.0`, no code
  change. Binary needs at most GLIBC 2.39, same as Zorin OS 18.
  Direct runtime libs: glib/gobject/gio, libstdc++, libpulse,
  libpulse-simple, libc/libm. X11/Wayland/xkbcommon/ALSA load
  dynamically at runtime.
- `./xpire --version` prints `xpire v0.5.1` and
  `--help` usage says xpire.
- Targeted unit tests pass: `cargo test --locked --profile fast
  -p yapfast-core --lib -- xpire links retention` — 38 passed,
  0 failed. Covers the new xpire tests (fake rows local + clear,
  tombstone + edit history, deletion without the setting), the
  clean-links code/signed guard, and upstream retention/links
  tests. Full workspace test suite and clippy were not run.
- Not tested: anything needing a Discord login or a display. No
  account was used.

## Zorin test checklist

Extract, then run from the folder (keep `yapfast-plugins` beside
`xpire`):

```bash
tar -xzf xpire-phase1-linux-x86_64.tar.gz
cd xpire-phase1
./xpire
```

If it complains about a missing library, install the usual desktop
ones and retry: `sudo apt install libpulse0 libasound2t64 libxkbcommon0 libwayland-client0 libglib2.0-0t64`

1. Cold start, QR login (fresh data folder, so it will ask).
2. Settings → xpire exists; toggles flip and survive a restart.
3. Silent typing on: type in a DM, check from your phone that no
   "typing..." shows. Off: it shows again.
4. Clean links on: send `https://example.com/?utm_source=x&id=4`,
   it arrives as `https://example.com/?id=4`. In backticks it stays.
5. Keep deleted on: have someone (or an alt) send then delete a
   message in the open channel. It stays, flagged red with a
   "deleted" tag. Edit-then-delete shows "before: …". Restart:
   still there. Right-click → Hide: gone for good.
6. Fake suite on: right-click a message → fake message/system/edit/
   reaction appear, marked "(fake, only on this device)". Settings →
   xpire → fake typing, fake DM. Restart: every fake is gone.
   Check from your phone: none of it ever existed there.
7. Pin a DM, restart, order holds.
8. Scroll a busy server, join voice, share screen on X11, close to
   tray and reopen. Idle RAM in System Monitor vs stock Yapfast.
9. Paste any error text exactly as it appears.
