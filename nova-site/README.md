# NOVA website

A local-first static product page for the NOVA Windows desktop companion. It has no build step, analytics, external fonts, or third-party scripts.

The page includes a browser-only power playground and animated previews using NOVA’s shipped desktop character sprites and an interactive wallpaper gallery built from locally bundled visual references. Wallpaper drag controls pan and tilt the scene image; they do not control the Windows wallpaper camera. Those website demos do not control the Windows app. The Windows app separately includes the Bucket B tray powers, reversible desktop and window controls, local desktop worlds with ambient layers, the manual screensaver, and the local app launcher.

## Preview locally

Open `index.html` or serve this folder with a static file server. The local preview is `http://127.0.0.1:4173/` while its server is running.

## Before publishing

1. Create and test the Polar product.
2. Set `POLAR_URL` near the bottom of `index.html` to the real checkout URL. Until then, purchase buttons stay disabled.
3. Run the Bucket B verification steps in `docs/BUCKET-B-TEST-PLAN.md` against the release EXE.
4. Deploy only this `nova-site/` folder. Keep `reference/` and the old Gemini `site/` draft out of deployment.

All artwork and demo effects are local to the page. Wallpaper scene references are bundled in `assets/` so the page does not request image URLs from ChatGPT or another external host.
