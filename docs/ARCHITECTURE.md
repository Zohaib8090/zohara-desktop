# Architecture

## Picture

```text
 preset file (data only)
        |
   crates/preset  ---->  shell-parts (bar, dock, island, Start menu, widgets)
                              |                    |
                       shell-surface          shell-services (tray, notifications, audio, network, power, media)
                    (GTK4 + layer-shell)
                              |
                      shell-adapter (traits)
                      /                    \
            adapter-kwin                adapter-standard
          (Plasma's KWin, now)        (zohara-compositor, later; standard Wayland protocols)
```

## Two desktops, one choice

Plasma is never removed. Until the takeover gate passes, our shell runs on Plasma. After it, the Zohara session is the default and Plasma remains a choice (switched in Zohara Settings). Keep the KWin adapter maintained: it is not temporary code.

## Repository layout

This is a standalone repository, delivered to users through Zohara's updates later.

```text
Cargo.toml                 workspace of the desktop side (session 2)
crates/
  shell-model/             plain types: ids, snapshots, events, commands (serde; no GTK, no Wayland)
  shell-adapter/           traits, Capabilities, a fake adapter for tests
  adapter-kwin/            Plasma protocols, KWin and Plasma D-Bus, panel switching, Windows key
  adapter-standard/        ext/wlr protocols (our compositor)
  shell-services/          tray, notifications, app menu, audio, network, power, media
  preset/                  schema, validation, migration, import/export, undo
  preset-ui/               GTK widgets for choosing and editing presets (Settings can embed it)
  shell-surface/           GTK + layer-shell: per-screen surfaces, popups, blur, auto-hide
  shell-parts/             part registry: bar, dock, island, launcher, widgets
bins/
  zohara-shell/            picks an adapter, loads a preset, draws
  zohara-shell-restore/    no GUI; puts Plasma back, runnable from a text console
compositor/                zohara-compositor (Smithay): its own Cargo workspace; depends on no GTK crate
tools/                     save, note and tick scripts (owner's)
packaging/                 session entry, systemd units, portal configuration, Arch package
presets/                   the four default presets
tests/                     one script per milestone; tests/lib/ shared helpers
```

## Boundary rules

1. Parts depend only on the model, the services and the adapter **traits**. Only the binary picks an adapter (probe Wayland globals first, environment variables second).
2. No protocol object, GTK type or D-Bus path appears in a trait signature or in `shell-model`.
3. Every feature that depends on the desktop underneath is gated by `Capabilities` and shows a visible disabled state when missing.
4. Ids are opaque strings; enums that may grow are `#[non_exhaustive]`.
5. An adapter sends a full snapshot after reconnecting. A failing adapter or service must not take the shell down.
6. The preset crate knows nothing about GTK.

## Starting interfaces (T0 refines them in Phase 0)

```rust
pub trait CompositorAdapter: Send + Sync {
    fn capabilities(&self) -> Capabilities;
    fn snapshot(&self) -> Snapshot;                 // outputs, windows, workspaces, revision
    fn events(&self) -> BoxStream<'static, Event>;  // ordered changes with revision
    fn window(&self, id: &WindowId, action: WindowAction) -> BoxFuture<'_, Result<()>>;
    fn workspace(&self, action: WorkspaceAction) -> BoxFuture<'_, Result<()>>;
    fn bind_launcher_key(&self, on: bool) -> BoxFuture<'_, Result<()>>;
}
pub enum WindowAction { Activate, Minimize(bool), Maximize(bool), Close, MoveTo(WorkspaceId), MinimizeTarget(Option<SurfaceRect>) }

pub trait SurfaceHost {   // UI thread only; implemented once with layer-shell
    fn place(&self, spec: &SurfaceSpec) -> Result<SurfaceHandle>; // output, layer, anchors, margins, reserved space, keyboard, auto-hide, blur
}
pub trait DesktopSettings {      // buttons, corners, wallpaper, colours, shortcuts, tiling: allow-listed
    fn apply(&self, wanted: &DesktopValues) -> Result<RestoreToken>;
    fn restore(&self, token: &RestoreToken) -> Result<()>;
}
pub trait SessionIntegration {   // only on a host desktop such as Plasma
    fn takeover(&self, plan: &Takeover) -> Result<RestoreToken>;
    fn restore(&self, token: &RestoreToken) -> Result<()>;
}
```

## Facts about KWin 6.7 (from research; prove each in its milestone)

| Need | How |
|---|---|
| Bars and popups | `zwlr_layer_shell_v1` and xdg popups (gtk4-layer-shell) |
| Blur | `ext_background_effect_v1`; GTK 4.23.3+ sends a blur region (expected from CSS `backdrop-filter`; unproven). No strength control: presets set tint and opacity only. Blur may be off: handle it |
| Window list, activate, minimise, close | `org_kde_plasma_window_management`. Restricted: a desktop file whose first `Exec` token is the **absolute path** of the shell binary with `X-KDE-Wayland-Interfaces=org_kde_plasma_window_management`; exactly one such file per binary; run `kbuildsycoca6`. A second file for the debug build. `wayland-protocols-plasma` carries an older version of the protocol (18 vs 21) |
| Virtual desktops | `org_kde_plasma_virtual_desktop_management` (available to every client) |
| System tray | StatusNotifier host; watcher is owned by kded6. Crate `system-tray` (no GTK3 feature) |
| Notifications | plasmashell owns the service. First coexist through `org.kde.NotificationManager.RegisterWatcher`; own the name only in a later milestone, never two servers |
| App menu | `application_menu` event + `com.canonical.dbusmenu`; coverage is partial, so fall back to the app name |
| Windows key | Register through `org.kde.kglobalaccel`; take the key from plasmashell, remember and restore it. Whether a bare Windows-key press binds this way is unproven |
| Auto-hide | `kde_screen_edge_manager_v1` on a layer surface; re-arm after each reveal |
| Hiding Plasma panels | No "hidden" mode exists. See "Takeover" |

`KWIN_WAYLAND_NO_PERMISSION_CHECKS=1` skips the permission check. Development VM only, never in shipped files.

## Takeover (Plasma panels off, and back)

This procedure comes from reading source code. **It has never been run**; milestone A3 proves it.

1. Write a journal first: copies of `plasma-org.kde.plasma.desktop-appletsrc`, `plasmashellrc`, the shortcut values to change, and a layout dump. Never overwrite a journal that has not been restored.
2. Reversible default: set each Plasma panel to auto-hide or an unused edge, recording old values. Notifications and applets keep working.
3. Remove panels only when our replacements for tray, notifications and launcher are running.
4. Restore: stop `plasma-plasmashell.service`, copy the Plasma panel files back, set the saved shortcuts again through `org.kde.kglobalaccel` on D-Bus (copying `kglobalshortcutsrc` is not enough: the keys are held by the window manager), start plasmashell.
5. `zohara-shell-restore` works from a text console; the shell's systemd unit gives up after repeated crashes and runs the restore. A broken shell always leaves a way to start programs.

## Our compositor must offer

layer-shell, xdg popups, clipboard data control, idle notification and screen power, output management, screen capture, the keyboard access a screen reader needs, ext-background-effect (we also draw the blur), a window list with activate, minimise and close (`wlr-foreign-toplevel-management`, beside `ext-foreign-toplevel-list`), `ext-workspace`, xdg-activation, session lock, fractional scale, text-input and input-method. At research time Smithay lacked ext-workspace and wlr foreign-toplevel modules **and had no headless backend**: budget to write all three (the headless backend and screenshots through it belong to C0 and C1).

## Window settings KWin cannot do

Some preset values (for example a window corner radius; Breeze only has rounded corners on or off) work only on our compositor. Gate them with `Capabilities` and fall back.

## Tiling while on Plasma

Optional and off by default: a third-party KWin script (research prefers Krohnkite from its Codeberg repository). The preset engine may only write allow-listed settings for an already installed script; it never installs code. Installing the script is the owner's decision. Never enable two tilers; never silently take `Meta+L`, `Meta+T` or `Meta+D`.

## Shell performance and quality gates

Measure, record and set limits in Phase 1: memory of the running shell, frame times of island and dock animation, startup time, CPU when idle (target: no wake-ups while nothing changes). Keyboard-only use and screen-reader names are part of "done" for every part.
