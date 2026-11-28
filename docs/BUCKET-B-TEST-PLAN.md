# NOVA Bucket B release verification

Updated: 23 November 2026

Launch pricing: $4.99 once for the first 10 customers, then $7.99 once. Character customization is deferred as an optional $2.49/month add-on. The Polar URL stays blank until the product checkout is ready.

## Current build evidence

| Check | Result | Evidence |
|---|---|---|
| Frontend production build | Passed | `npm run build`; includes six local photo-style world assets in the Windows app. |
| Rust checks | Passed | `cargo fmt --check` and `cargo check --release` using `target/nova-check`. |
| Automated tests | Passed | 141 passed, 0 failed using `node --experimental-strip-types --test tests/character/*.test.ts tests/*.test.ts`. These tests cover pure logic and rendering behavior; they do not exercise Windows tray or Explorer integration. |
| Standalone Windows EXE | Built; launch smoke check partial | `release/NOVA.exe`; 6,669,312 bytes; SHA-256 `CF9C659BB90E167C1C6912D581AB0E18B4F72D7B08EC130BE7CD9A0213327E8A`. Build: `npm run tauri build -- --no-bundle` (custom target directory to avoid an existing Cargo lock). Checksum is in `release/NOVA.exe.sha256`. |
| Installer packages | Blocked | The 14–15 Nov MSI and NSIS setup remain stale. MSI bundling reached WiX but ICE validation could not access the Windows Installer service. NSIS generated a current installer script, then `makensis.exe` failed to start with Windows error “Illegal System DLL Relocation.” The standalone EXE is the Polar deliverable. |
| EXE launch smoke check | Partial pass | Started the exact `release/NOVA.exe`; PowerShell confirmed a live `NOVA` process with a top-level window titled `Nova`. CUA did not enumerate this transparent window, so its visible controls and interactions could not be inspected in this pass. |
| Old copy cleanup | Passed | `E:\sem2_projects\Nova` no longer exists. The release file is `E:\Desktop_Companion\release\NOVA.exe`. |
| Website response/assets | Passed | Local page at `http://127.0.0.1:4173/` opened in the in-app browser with local imagery. The site has no `$3.99` or Gumroad copy; `POLAR_URL` is intentionally empty until the user supplies the Polar checkout URL. |
| Website interactions | Passed for sampled controls | The browser-only spiderweb demo responded to a scene click; Next wallpaper changed the selected scene; the privacy FAQ expanded with on-demand title-listing disclosure. Seven scene buttons, ambient/time/layer controls are present. The Eiffel view pans a still reference image; it is not a full 3D model orbit. |
| Windows Bucket B runtime | Pending | 141 automated tests pass; the frontend build and Rust release check pass. The new EXE process starts with a top-level `Nova` window. CUA could not attach to that transparent window, so tray controls and feature interactions still need on-screen verification. |

## Source review fixes in this build

- Window restore records now contain only HWND and process ID, so changing window titles do not block restoration; old title-bearing records remain readable because extra JSON fields are ignored.
- The picker filters Explorer shell classes, tool windows and DWM-cloaked windows. Hiding is verified after the native request and reports a failure instead of claiming success.
- Power overlays now set monitor bounds in physical pixels, including on mixed-DPI displays.
- Live wallpapers now use a separate desktop-layer window per monitor, each sized to that monitor; hidden wallpaper canvases stop their animation loop.
- Remembered NOVA position is clamped to a connected display at startup and saved after dragging settles; the NSIS uninstaller hook removes NOVA's startup registry entry.
- Tray commands are grouped into Powers, Desktop and Windows submenus; left-click opens the menu, and NOVA has a visible × quit control. All current Bucket B actions remain enabled.
- Launcher can cast Fireball, Snowball, Spiderweb or Lightning before launching the confirmed app, then draw a tether to the app window. Cast destination is the display center until the app window exists.
- Spiderweb rendering grows for 1.2 seconds using irregular anchors, curved silk spans and glints, then remains static until the power timeout.
- Visual masking now opens a draggable always-on-top cover with woven rug, spiderweb, frost, shadow and ember styles; apps beneath remain open.
- The website privacy FAQ now discloses that visible window titles are listed on demand for window controls, while clarifying that NOVA does not capture screen contents or monitor global keystrokes.
- The unused pre-B power prototypes and unshipped customization scaffolding were removed; Track C remains deferred.
- The project did not contain a separately named `nova-icon-1024.png`; it was created as a native 1024×1024 crop from the supplied high-resolution NOVA artwork in `reference/`, then used to regenerate the Tauri icons.

The browser power playground is a website-only simulation. It does not send commands to the Windows app. The website's photo-style scene images come from the supplied ChatGPT visual references and are stored locally; the app includes the six desktop-world scenes from the gallery.

## Bucket B feature inventory

| Feature | Current source wiring | Runtime status |
|---|---|---|
| Fireball, Snowball, Spiderweb | Tray powers, animated cast, timed cleanup and Clear; launcher can cast before app launch | Pending |
| Lightning and Rainfall | Tray powers with timed overlays and Clear | Pending |
| Desktop visual mask | Draggable always-on-top rug, web, frost, shadow or ember cover; close with its visible × | Pending |
| Application-window masking | On-demand visible-window picker; native confirmation; restore in panel and tray | Pending |
| Live wallpapers | Six selectable scenes attached behind Windows desktop icons; start/pause | Pending; Explorer integration needs Windows verification |
| Ambient mode | Local atmosphere selection (Rain, Snow, Wind, Fog, Aurora, Stars, Water, Fireflies, Clear) | Pending |
| Screensaver | Manual multi-monitor NOVA scene; key or click exits; no idle watcher | Pending |
| App launcher | Native `.exe` selection, local storage, native confirmation and launch; working-directory set to app folder | Pending |
| Launcher tether | Rust obtains the launched process window bounds and draws a short per-monitor tether | Pending |
| Start with Windows / remembered position | Optional startup confirmation and saved local window position | Pending |

## Windows test procedure

Launch `E:\Desktop_Companion\release\NOVA.exe`. Check Task Manager first and close only a stale NOVA process if its executable path points to an old build. Do not run two NOVA copies together. Record Windows version, display scaling, monitor count, build hash, and screenshots or video.

### Powers and visual mask

1. From the NOVA tray menu, run **Fireball**, **Snowball**, **Spiderweb**, **Lightning**, and **Rainfall**, one at a time.
2. Confirm each appears across every connected display, ignores pointer input, does not steal focus, and clears itself by 15 seconds.
3. Use **Clear desktop effect** during an effect and confirm it disappears immediately.
4. Open **Desktop visual mask…**. Select woven rug, spiderweb, frost, shadow or embers. Drag the floating cover over desktop icons and app windows, confirm it obscures the area underneath without closing or moving apps, then close with ×.
5. With an unsaved Notepad draft focused, start each tray effect and continue typing. Verify no text is lost and no effect intercepts input.

Capture one image or video during an effect, one immediately after Clear, and one after the 15-second timeout.

### Window masking and launcher

1. Open **Hide / restore application windows…**. Choose a Notepad window containing unsaved text, accept NOVA's native confirmation, and confirm it hides without closing.
2. Restore from the panel and from **Restore hidden application windows** in the tray. Verify the unsaved text remains.
3. Open **App launcher…**, choose `C:\Windows\System32\notepad.exe`, and confirm selection does not launch it.
4. Press Launch and accept the native confirmation; verify Notepad opens. Repeat and cancel; verify it does not launch. Remove the saved app and verify the launcher clears it.
5. Choose an app with an obvious window, launch it, and verify the brief energy tether connects NOVA to that window.
6. Quit and reopen NOVA; verify launcher selection persists locally.

### Desktop worlds, ambient mode and screensaver

1. Open **Desktop worlds**. Select Paris at Night, Neon Metropolis, Frozen Wilderness, Tropical Escape, Superhero Headquarters, and Zen Garden.
2. Toggle Ambient mode and each layer: Rain, Snow, Wind, Fog, Aurora, Stars, Water, Fireflies, and Clear.
3. Start the live wallpaper. Confirm it sits behind desktop icons, icons remain clickable, foreground app windows cover it, and the tray **Pause live wallpaper** restores the normal desktop. Restart NOVA and verify world settings persist.
4. Repeat with one monitor, then a multi-monitor layout including a vertically offset display. Record mixed DPI behavior and any black/white transparency artifacts.
5. From the tray, choose **Start NOVA screensaver**. Verify each monitor is covered and any key or click exits immediately without closing an app. Confirm the screensaver does not start from idle time on its own.

### Startup and position

1. Move NOVA, hide it, and reopen it; verify the position is remembered.
2. Enable **Start with Windows**, accept the prompt, sign out/in or reboot, and verify it starts. Disable it and verify it no longer starts automatically.

## Website preview checklist

Open [the local website preview](http://127.0.0.1:4173/) while the static server is running.

1. In **Your turn**, select Spiderweb and click several locations. Verify webs travel from a corner to each click. Try Fireball, Snowball and Lightning and confirm each animates then clears.
2. In **NOVA · three-view model**, select Front, Profile and Rear; confirm the crop, selected button and status label update.
3. In **Wallpaper carousel**, select all seven locally bundled views: Paris at Night, Neon Metropolis, Frozen Wilderness, Tropical Escape, Superhero Headquarters, Zen Garden, and Eiffel Tower · View. Use the arrow buttons and drag across the image; the tower remains upright while the photo view pans.
4. Change the time, toggle Ambient mode, and test Rain, Snow, Wind, Fog, Aurora, Stars, Water and Fireflies. Check Subtle/Balanced/Cinematic, keyboard focus, mobile layout, and persistence after refresh.
5. Confirm the displayed price is $4.99 for the first 10 customers then $7.99, no $3.99/Gumroad references remain, character customization is marked as a future $2.49/month add-on, and no purchase button opens while `POLAR_URL` is empty.

Website checks verify only the website demo. They do not establish that the corresponding Windows app behavior works.

## Results ledger

Record every manual check as `Pass`, `Fail`, or `Blocked`, with the EXE hash, Windows version, display scaling, monitor layout, date, and evidence filename. Keep observed behavior separate from source-level expectations. Track C and D remain deferred until the user confirms.
