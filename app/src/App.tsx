import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { NovaSprite } from "./character/NovaSprite";
import type { NovaSpriteHandle } from "./character/NovaSprite";
import { createPointerController } from "./pointerController";
import type { PointerController } from "./pointerController";
import { VISIBILITY_EVENT, applyVisibility } from "./visibility";
import { PowerOverlay } from "./powers/PowerOverlay";
import { DesktopWorlds, WallpaperCanvas } from "./DesktopWorlds";
import { DesktopRug } from "./DesktopRug";

function Companion() {
  const sprite = useRef<NovaSpriteHandle>(null);
  const stage = useRef<HTMLElement>(null);
  const controller = useRef<PointerController | null>(null);

  // Drag, click and hover rules live in pointerController (pure, tested). The window stays
  // draggable from anywhere; click-to-hop and hover-to-react only count on Nova's silhouette.
  if (!controller.current) {
    controller.current = createPointerController({
      hitTest: (x, y) => sprite.current?.hitTest(x, y) ?? false,
      send: (event) => sprite.current?.send(event),
      startDrag: () => {
        getCurrentWindow().startDragging().catch(console.error);
      },
      setCursor: (cursor) => {
        if (stage.current) stage.current.style.cursor = cursor;
      },
    });
  }
  const pointer = controller.current;

  // Rust tells us when the tray or a second launch hides/shows the window; pause while hidden.
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | null = null;
    listen<boolean>(VISIBILITY_EVENT, (e) => applyVisibility(sprite.current, e.payload))
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(console.error);
    return () => {
      cancelled = true;
      unlisten?.();
    };
  }, []);

  return (
    <main
      ref={stage}
      className="stage"
      onMouseDown={(e) => pointer.down(e)}
      onMouseMove={(e) => pointer.move(e)}
      onMouseUp={(e) => pointer.up(e)}
      onMouseLeave={() => pointer.leave()}
    >
      <NovaSprite ref={sprite} />
    </main>
  );
}

function Launcher() {
  const [path, setPath] = useState("");
  const [launchPower, setLaunchPower] = useState("none");
  const [status, setStatus] = useState("Choose an app to add it to your launcher.");
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    let cancelled = false;
    Promise.all([
      invoke<string | null>("get_selected_app"),
      invoke<string>("get_launcher_power"),
    ])
      .then(([selected, power]) => {
        if (!cancelled) {
          if (selected) setPath(selected);
          setLaunchPower(power);
        }
      })
      .catch((error) => { if (!cancelled) setStatus(String(error)); });
    return () => { cancelled = true; };
  }, []);

  async function chooseApp() {
    setBusy(true);
    try {
      const selected = await invoke<string | null>("choose_launcher_app");
      if (!selected) return;
      setPath(selected);
      setStatus("Added. Launch it whenever you choose.");
    } catch (error) {
      setStatus(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function launchApp() {
    if (!path) return;
    setBusy(true);
    try {
      const launched = await invoke<boolean>("launch_selected_app");
      setStatus(launched ? "Application launched." : "Launch cancelled.");
    } catch (error) {
      setStatus(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function clearApp() {
    setBusy(true);
    try {
      await invoke("clear_selected_app");
      setPath("");
      setStatus("Launcher cleared.");
    } catch (error) {
      setStatus(String(error));
    } finally {
      setBusy(false);
    }
  }

  return (
    <main className="launcher">
      <p className="launcher-kicker">NOVA · DESKTOP POWER</p>
      <h1>App launcher</h1>
      <p className="launcher-description">Choose a Windows app. NOVA saves the path on this PC and launches it only when you ask.</p>
      <div className="launcher-target" title={path}>{path ? path.split(/[\\/]/).pop() : "No app selected"}</div>
      <label className="launcher-power-choice">Power before every launch
        <select value={launchPower} onChange={(event) => {
          const next = event.target.value;
          const previous = launchPower;
          setBusy(true);
          setLaunchPower(next);
          void invoke("set_launcher_power", { power: next })
            .then(() => setStatus("Saved. NOVA will use this power for every app launch."))
            .catch((error) => {
              setLaunchPower(previous);
              setStatus(String(error));
            })
            .finally(() => setBusy(false));
        }} disabled={busy}>
          <option value="none">No power</option>
          <option value="fire">Fireball</option>
          <option value="snow">Snowball</option>
          <option value="web">Spiderweb</option>
          <option value="lightning">Lightning</option>
        </select>
      </label>
      <div className="launcher-actions">
        <button onClick={() => void chooseApp()} disabled={busy}>Choose app</button>
        <button onClick={() => void launchApp()} disabled={!path || busy}>Launch</button>
        {path && <button className="launcher-clear" onClick={clearApp} disabled={busy}>Remove</button>}
      </div>
      <p className="launcher-status" role="status">{status}</p>
      <p className="launcher-note">Only .exe files · no command shell or arguments · stays on this PC</p>
    </main>
  );
}

type WindowCandidate = { id: number; title: string };

function WindowMaskPanel() {
  const [windows, setWindows] = useState<WindowCandidate[]>([]);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("Window titles are read only when you open or refresh this panel.");

  async function refresh() {
    setBusy(true);
    try {
      const result = await invoke<WindowCandidate[]>("list_application_windows");
      setWindows(result);
      setStatus(`${result.length} visible application window${result.length === 1 ? "" : "s"} found.`);
    } catch (error) {
      setStatus(String(error));
    } finally {
      setBusy(false);
    }
  }

  async function hideWindow(target: WindowCandidate) {
    setBusy(true);
    try {
      await invoke("hide_application_window", { windowId: target.id });
      setWindows((current) => current.filter((item) => item.id !== target.id));
      setStatus("Window hidden. It remains open; use Restore hidden windows to show it again.");
    } catch (error) {
      setStatus(String(error));
      await refresh();
    } finally {
      setBusy(false);
    }
  }

  async function restoreAll() {
    setBusy(true);
    try {
      const restored = await invoke<number>("restore_application_windows");
      setStatus(`${restored} hidden window${restored === 1 ? "" : "s"} restored.`);
      await refresh();
    } catch (error) {
      setStatus(String(error));
    } finally {
      setBusy(false);
    }
  }

  useEffect(() => { void refresh(); }, []);

  return (
    <main className="window-mask-panel">
      <p className="launcher-kicker">NOVA · REVERSIBLE WINDOW CONTROLS</p>
      <h1>Hide a window. Bring it back.</h1>
      <p className="launcher-description">NOVA never closes the selected app. Windows are listed only when you open or refresh this panel. Every hide action asks for confirmation.</p>
      <div className="window-mask-actions">
        <button onClick={() => void refresh()} disabled={busy}>Refresh windows</button>
        <button className="launcher-clear" onClick={() => void restoreAll()} disabled={busy}>Restore hidden windows</button>
      </div>
      <p className="launcher-status" role="status">{status}</p>
      <ul className="window-mask-list">
        {windows.map((target) => (
          <li key={target.id}>
            <span title={target.title}>{target.title}</span>
            <button onClick={() => void hideWindow(target)} disabled={busy}>Hide…</button>
          </li>
        ))}
      </ul>
      <p className="launcher-note">No screen capture, content access, or keystroke monitoring. Hidden apps stay open and keep their work.</p>
    </main>
  );
}

type DesktopMaskStyle = "frost" | "dim" | "ember" | "web" | "rug";
function DesktopVisualMaskPanel() {
  const [style, setStyle] = useState<DesktopMaskStyle>("rug");
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("Choose a desktop cover and drag it over anything you want to obscure.");
  async function applyMask() {
    setBusy(true);
    try {
      await invoke("apply_desktop_visual_mask", { preset: "drag", style });
      setStatus("Cover opened. Drag it across the desktop; close it with × when finished.");
    } catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  }
  return <main className="visual-mask-panel">
    <p className="launcher-kicker">NOVA · DESKTOP VISUAL MASK</p>
    <h1>Drag a cover over your desktop</h1>
    <p className="launcher-description">The cover floats above open windows and desktop icons. Drag it over the area you want to hide. Nothing is moved, closed, or deleted.</p>
    <h2>Style</h2>
    <div className="visual-mask-options styles">
      {([ ["rug", "Woven rug"], ["web", "Spiderweb"], ["frost", "Frost"], ["dim", "Shadow"], ["ember", "Embers"] ] as const).map(([value, label]) => (
        <button key={value} type="button" aria-pressed={style === value} onClick={() => setStyle(value)}>{label}</button>
      ))}
    </div>
    <button className="visual-mask-apply" type="button" disabled={busy} onClick={() => void applyMask()}>Open draggable cover</button>
    <p className="launcher-status" role="status">{status}</p>
    <p className="launcher-note">Always on top · drag to reposition · close to clear · local visual effect</p>
  </main>;
}

function Screensaver() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const exiting = useRef(false);
  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    let frame = 0;
    let width = 0;
    let height = 0;
    const stars = Array.from({ length: 180 }, (_, i) => ({
      x: (i * 7919 % 997) / 997,
      y: (i * 3571 % 991) / 991,
      r: .4 + (i % 5) * .35,
      phase: i * .83,
    }));
    const resize = () => {
      width = window.innerWidth;
      height = window.innerHeight;
      canvas.width = Math.max(1, Math.round(width * Math.min(1, devicePixelRatio || 1)));
      canvas.height = Math.max(1, Math.round(height * Math.min(1, devicePixelRatio || 1)));
      ctx.setTransform(canvas.width / width, 0, 0, canvas.height / height, 0, 0);
    };
    const draw = (now: number) => {
      const t = now * .001;
      const sky = ctx.createLinearGradient(0, 0, width, height);
      sky.addColorStop(0, "#050817"); sky.addColorStop(.48, "#102653"); sky.addColorStop(1, "#090d25");
      ctx.fillStyle = sky; ctx.fillRect(0, 0, width, height);
      for (let i = 0; i < 3; i++) {
        const x = width * (.18 + i * .34) + Math.sin(t * .07 + i) * width * .025;
        const y = height * (.28 + (i % 2) * .26);
        const glow = ctx.createRadialGradient(x, y, 0, x, y, Math.min(width, height) * .42);
        glow.addColorStop(0, ["rgba(30,116,218,.18)", "rgba(117,52,191,.16)", "rgba(27,205,217,.12)"][i]);
        glow.addColorStop(1, "rgba(8,15,42,0)"); ctx.fillStyle = glow; ctx.fillRect(0, 0, width, height);
      }
      for (const star of stars) {
        ctx.fillStyle = `rgba(225,243,255,${.25 + .65 * (.5 + .5 * Math.sin(t * .8 + star.phase))})`;
        ctx.beginPath(); ctx.arc(star.x * width, star.y * height, star.r, 0, Math.PI * 2); ctx.fill();
      }
      const x = width * .72, y = height * .52, planet = Math.min(width, height) * .13;
      ctx.save(); ctx.translate(x, y); ctx.rotate(-.22); ctx.strokeStyle = "rgba(122,222,255,.68)"; ctx.lineWidth = 2;
      ctx.shadowColor = "#54cafa"; ctx.shadowBlur = 20; ctx.beginPath(); ctx.ellipse(0, 0, planet * 1.9, planet * .52, 0, 0, Math.PI * 2); ctx.stroke();
      const sphere = ctx.createRadialGradient(-planet * .35, -planet * .38, 1, 0, 0, planet);
      sphere.addColorStop(0, "#80d8ff"); sphere.addColorStop(.45, "#365fbc"); sphere.addColorStop(1, "#101833");
      ctx.fillStyle = sphere; ctx.beginPath(); ctx.arc(0, 0, planet, 0, Math.PI * 2); ctx.fill(); ctx.restore();
      ctx.textAlign = "center"; ctx.fillStyle = "#eaf7ff"; ctx.font = `700 ${Math.max(28, Math.min(64, width * .045))}px Segoe UI, sans-serif`; ctx.fillText("NOVA", width * .5, height * .79);
      ctx.fillStyle = "rgba(197,218,247,.68)"; ctx.font = "15px Segoe UI, sans-serif"; ctx.fillText("A little quiet between missions.", width * .5, height * .79 + 30);
      frame = requestAnimationFrame(draw);
    };
    resize(); window.addEventListener("resize", resize); frame = requestAnimationFrame(draw);
    return () => { cancelAnimationFrame(frame); window.removeEventListener("resize", resize); };
  }, []);

  useEffect(() => {
    const exit = () => {
      if (exiting.current) return;
      exiting.current = true;
      void invoke("exit_screensaver").catch((error) => { exiting.current = false; console.error(error); });
    };
    window.addEventListener("keydown", exit);
    return () => window.removeEventListener("keydown", exit);
  }, []);

  return <main className="screensaver" onClick={() => void invoke("exit_screensaver").catch(console.error)}>
    <canvas ref={canvasRef} aria-hidden="true" />
    <button type="button" onClick={(event) => { event.stopPropagation(); void invoke("exit_screensaver").catch(console.error); }}>Click or press any key to return</button>
  </main>;
}

function SettingsPanel() {
  const [startup, setStartup] = useState<boolean | null>(null);
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("Settings are saved locally on this PC.");
  useEffect(() => {
    let cancelled = false;
    invoke<boolean>("is_startup_enabled")
      .then((enabled) => { if (!cancelled) setStartup(enabled); })
      .catch((error) => { if (!cancelled) setStatus(String(error)); });
    return () => { cancelled = true; };
  }, []);
  async function changeStartup(enabled: boolean) {
    setBusy(true);
    try {
      const actual = await invoke<boolean>("set_startup_enabled", { enabled });
      setStartup(actual);
      setStatus(actual ? "NOVA will start when you sign in to Windows." : "NOVA will not start automatically.");
    } catch (error) {
      setStatus(String(error));
    } finally {
      setBusy(false);
    }
  }
  return <main className="settings-panel">
    <p className="launcher-kicker">NOVA · THIS PC</p>
    <h1>Settings</h1>
    <section className="setting-row">
      <span><strong>Start with Windows</strong><small>Optional. NOVA asks before adding itself to your account’s startup list.</small></span>
      <input type="checkbox" checked={startup ?? false} disabled={startup === null || busy} onChange={(event) => void changeStartup(event.target.checked)} aria-label="Start NOVA with Windows" />
    </section>
    <section className="setting-row">
      <span><strong>Remember NOVA’s position</strong><small>Enabled. The last desktop position is saved locally when NOVA exits.</small></span>
      <span className="setting-on">On</span>
    </section>
    <p className="launcher-status" role="status">{status}</p>
    <p className="launcher-note">No screen capture, cloud sync, or keystroke logging. Startup is optional and can be turned off here. Local startup diagnostics are saved to %LOCALAPPDATA%\NOVA\logs\startup.log.</p>
  </main>;
}

function App() {
  const params = new URLSearchParams(window.location.search);
  if (params.has("rug")) return <DesktopRug initialStyle={(params.get("style") as DesktopMaskStyle) || "rug"} />;
  if (params.has("launcher")) return <Launcher />;
  if (params.has("windows")) return <WindowMaskPanel />;
  if (params.has("visual-mask")) return <DesktopVisualMaskPanel />;
  if (params.has("screensaver")) return <Screensaver />;
  if (params.has("worlds")) return <DesktopWorlds />;
  if (params.has("wallpaper")) return <WallpaperCanvas />;
  if (params.has("settings")) return <SettingsPanel />;
  if (params.has("powers")) return <PowerOverlay initialEffect={params.get("effect") ?? "fire"} />;
  return <Companion />;
}

export default App;
