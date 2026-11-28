# NOVA: coordination (lean, 21 Nov 2026)

Full history of earlier planning and POC results: `docs/coordination-archive.md`. Read this file first; open the archive only if needed.

## 1. Goal and rules
- **Goal:** USD 1,000 revenue by 30 Nov 2026 with **zero development spend**.
- **Launch product:** the Windows companion plus the first user-triggered Bucket B previews. **$4.99 one-time for the first 10 customers, then $7.99 one-time**, sold through **Polar** (hosted checkout; deliver the standalone Windows EXE). Character customization is a future optional **$2.49/month add-on** for monthly character and wallpaper drops; do not start Track C now.
- **Non-negotiable:** all user data stays local; no cloud storage or sync; no paid development APIs or unlicensed assets; the future $2.49/month customization add-on is a product-pricing decision, not part of this release; no background screen reading or keystroke monitoring; never advertise planned features as available; preserve the NOVA character identity; never silently drop a roadmap item; do not mix tracks without documenting it.

## 2. Tracks
| Track | What | Status |
|---|---|---|
| A | Overlay character: idle, hover-react, click-hop, drag, tray, hide/show, hit mask | **Sell now** |
| B | User-triggered desktop powers and reversible desktop tools | Release build available; feature-level runtime checks still open. See inventory below. C and D remain paused |
| C | Character customization and monthly character/wallpaper add-on | Do not implement now; show as Coming soon at $2.49/month. Start only after user confirms after B. Unused customization prototypes were removed. |
| D | News and vocabulary | Paused until user confirms after B. Not committed; only if customers ask |

## 3. Status (what is known, and how)
**Verified by the user on Windows (release build, 15 Nov, placeholder art):** launch, transparency, drag, click, tray hide/show/quit, process exit, always-on-top over ordinary windows, no taskbar entry, single instance, DPI 100/125/150%.
**Verified in this session (23 Nov):** 141 automated tests pass after removing unused pre-B prototypes and deferred customization scaffolding; frontend production build and `cargo fmt --check` / `cargo check --offline` pass. The fresh optimized standalone EXE was selected in the Windows UI from `release/NOVA.exe`; NOVA rendered and its pose changed on click. The local website was opened in-browser; sampled carousel, power-demo and privacy FAQ interactions worked. Tray-driven feature behavior is still not verified.
**Still unverified:** runtime behavior of powers while typing in another app, launcher selection/launch, live wallpaper and ambient rendering, screensaver exit, window hide/restore, visual-mask bounds and timeout, hit-mask behavior with production art, hide/show pause, clean-PC delivery, CPU/RAM, multi-monitor layout/transparency, and SmartScreen. Polar delivery uses a standalone EXE, not an installer.
**Implemented in current source, runtime pending:** optional Windows startup with native confirmation and local window-position saving/restoration. Licence keys, auto-update and code signing are outside this release scope.
**Untested:** multiple monitors (incl. mixed DPI and different aspect ratios, unplugging a monitor), full-screen apps/games, SmartScreen on the unsigned EXE.
**Current source status (23 Nov):** 141 automated tests pass; the frontend build, Rust formatting, and Rust release check pass. A fresh standalone EXE is at `release/NOVA.exe` (SHA-256 `CF9C659BB90E167C1C6912D581AB0E18B4F72D7B08EC130BE7CD9A0213327E8A`). It starts with a top-level window titled `Nova`, but CUA did not expose its transparent window for visual interaction checks. Source now includes a visible quit button, left-click tray menu, launcher casts, natural web drawing, and a draggable desktop cover. Feature-level Windows runtime checks remain required. Installer packages are stale; the standalone EXE is the Polar deliverable. The website checkout link remains blank pending the Polar URL; publication is not verified.

### Bucket B inventory from the GPT roadmap

| # | Feature | Current implementation status |
|---|---|---|
| 1 | Fire power | Tray preview, procedural effect with a 15-second Rust timeout; runtime check pending |
| 2 | Snowball power | Tray preview, snowball and brief snow effect with a 15-second Rust timeout; runtime check pending |
| 3 | Spiderweb power | Irregular layered web strands animate open for 1.2 seconds, clearable from tray or after 15 seconds; runtime check pending |
| 4 | Desktop visual masking | Draggable always-on-top cover with rug, web, frost, shadow or ember style; close with visible ×; underlying apps remain open |
| 5 | Application-window masking | Explicit visible-window picker, native confirmation, hide without closing, restore controls, and local crash-recovery records implemented; runtime check pending |
| 6 | Live wallpapers | Six scene controls and native Explorer desktop-layer attachment wired; runtime verification required because WorkerW discovery is undocumented |
| 7 | Ambient mode | Local app controls for scene, manual ambient toggle, and atmosphere layer; runtime verification pending |
| 8 | Screensaver | Manual multi-monitor screensaver view, exits on click/key; runtime pending; no idle watcher |
| 9 | Additional visual effects | Timed tray previews include Lightning and Rainfall; atmosphere layers include rain, snow, wind, fog, aurora, stars, water and fireflies |
| 10 | Superhero app launcher | Native `.exe` picker, Rust persistence/validation and OS confirmation; optional Fireball, Snowball, Spiderweb or Lightning cast before launch, then tether to real app window |

Do not call Bucket B complete until remaining app features, release packaging, and installed-build checks pass. Continue with native runtime checks for live wallpaper/ambient, selectable visual masking, powers, window masking, launcher, screensaver, settings and remaining effects. Keep C and D paused until the user confirms.

## 4. Repo map and commands (from `app/`)
- Overlay: `src/App.tsx` (wiring), `src/pointerController.ts` (drag/click/hover rules), `src/visibility.ts`, `src/character/` (manifest, state machine, frame player, canvas player, atlas loader, hit mask, `NovaSprite.tsx`, `nova/manifest.prototype.json`, `nova/atlases/*.webp`), `src-tauri/src/lib.rs` (tray, single instance, `nova-visibility` event).
- Art tool: `tools/build_sheet_atlases.py` (cuts the character sheet into atlases). Measuring: `tools/measure-nova.ps1`.
- Tests: `node --experimental-strip-types --test tests/character/*.test.ts tests/*.test.ts`. Build: `npm run build`, `npm run tauri dev`, `npm run tauri build -- --no-bundle` for the Polar EXE.
- Art is a prototype cut from a character sheet (7 idle, 6 react, 6 hop frames, about 225 px tall). Production frames should be regenerated from the master image (about 2x size, flat or transparent background), then rebuilt with the tool.

## 5. Launch plan, 21 Nov onward (A, website, first B release; pause before C/D)
1. Verify `release/NOVA.exe`: art, interactions, launcher, powers, click-through, auto-clear, and focus retention while typing. Repeat on a clean PC. The current release has launched successfully, but feature-level checks remain open.
2. Supply a 1024 px app-icon source (not present in the project yet), regenerate Windows icons, and rebuild.
3. Polar: upload the final `release/NOVA.exe`. After the user shares the checkout URL, put it in `POLAR_URL` in `nova-site/index.html` and test delivery.
4. Publish `nova-site/` free after Polar URL and support email are ready. Exclude `reference/` from deployment.
5. Finish Bucket B, rebuild and verify the installed EXE, then publish the aligned website. Keep C and D paused until the user confirms.
## 6. Website review findings (Gemini `site/`) and resolution
Fake default Gumroad URL in four places; NOVA vanished about 43% of the time (12-frame idle config against a 7-frame atlas); hero image covered the headline and buy button; Google Fonts and `gumroad.js` loaded for every visitor despite a "no tracking" promise; invented claims (refund promise, 50 MB footprint, "multi-monitor supported", "12-frame loop", competitor comparisons); internal "Track A/B/C/D" wording and a "pay again for B/C/D" line contradicting the pricing decision; a weather/powers simulator in the hero that blurs available and planned; 13 MB of unused PNGs including a third-party logo; invalid `_redirects` and `vercel.json`. **Resolution:** `nova-site/` is the current clean static product page (local assets, no external scripts/fonts/analytics, a single price, blank Polar checkout URL by default). Keep the old `site/` Gemini draft out of deployment.

## 6.1 Current website interaction and test evidence
The local `nova-site/` page has browser-only power and ambient/world demos. The current app source now wires six local animated desktop worlds, manual ambient/layer controls, reversible application-window controls, launcher, manual screensaver, optional startup and remembered position. The Explorer desktop-layer integration and app behavior still need runtime verification. The standalone EXE contains the draggable desktop cover, cast-before-launch sequence and improved spiderweb; runtime verification remains. The FAQ was aligned with supported startup/position, screensaver, window-restore and privacy behavior. Keep the old `site/` Gumroad/$3.99 draft out of deployment. The detailed test ledger is `docs/BUCKET-B-TEST-PLAN.md`.
## 7. Lessons from the Nagomi launch thread (Reddit, for planning)
| Observation | Applies to | Decision |
|---|---|---|
| Different monitor aspect ratios | A now | Overlay is a fixed 220x240 window, so ratio is not an issue; risks are mixed DPI, off-screen position after unplugging, and dragging between monitors. Test and clamp (launch plan 5). Future full-screen wallpaper/ambient needs one window per monitor (B) |
| Licence works on one computer; stop duplicating or reselling; "3 computers for $10" bundle | Commercial | See section 8 |
| Motion only when no window covers the desktop; pond paused on app click but broke with windowed games | B | Wallpaper/ambient mode needs "pause when covered" and must not rely on cursor capture. Not in A |
| First click that focuses the desktop was treated as an interaction | B | Ignore the first click after focus change when wallpaper modes exist |
| "Call fish on click" off removed the ripples | B/C | Keep effects and reactions as separate toggles (for example: effect on click on/off, Nova follows on/off) |
| Click the desktop for lightning, rain or snow; ambient, day and night | B | Fire/snow/web/lightning/rainfall tray previews and selectable desktop atmosphere layers are wired; user-triggered wallpaper weather and ambient/day-night remain local controls |
| Screensaver with lock and shortcut launching | B | Manual NOVA screensaver is implemented; automatic idle activation and lock integration are not included |
| In-app update check ("Settings, About") | Later | Needs a network call. For now: updates are a new download from Polar; mention it in the post-purchase email |
| "Sleekest website" praise | Site | Site quality is a sales lever; keep it fast and honest |

## 8. Licensing and anti-duplication (decision needed)
Nothing can fully stop someone sharing an EXE. Options, cheapest first:
1. **Launch with none** (recommended for 30 Nov): Polar product settings issue a licence key per sale if enabled; confirm the chosen settings before launch.
2. **v1.1 activation** (free): the app asks for the key once and verifies it against Polar's licence API (it can count uses, so one key works on N computers). Costs: a network call (privacy page must say so), a "licence" screen, offline grace handling, and some buyers will dislike it.
3. **Bundles** such as "3 computers for $10": sell as a Polar product variant; relies on option 2 to enforce.
Do not build 2 or 3 before sales prove demand.

## 9. Open decisions and manual actions
- Support email address; Polar product URL; confirm refund policy (none is promised on the site).
- Decide on licensing (section 8), code signing (costs money; unsigned installer will show SmartScreen), and whether to regenerate production frames before or after launch.
