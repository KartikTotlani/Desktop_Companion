import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { drawZenButterflies } from "./zenButterflies";

type Scene = "paris" | "neon" | "frozen" | "tropical" | "hq" | "zen";
type Layer = "none" | "rain" | "snow" | "wind" | "fog" | "aurora" | "stars" | "water" | "fireflies";
type WorldSettings = { scene: Scene; ambient: boolean; layer: Layer };
const scenes: { id: Scene; name: string }[] = [
  { id: "paris", name: "Paris at Night" }, { id: "neon", name: "Neon Metropolis" },
  { id: "frozen", name: "Frozen Wilderness" }, { id: "tropical", name: "Tropical Escape" },
  { id: "hq", name: "Superhero Headquarters" }, { id: "zen", name: "Zen Garden" },
];
const layers: { id: Layer; name: string }[] = [
  { id: "none", name: "Clear" }, { id: "rain", name: "Rain" }, { id: "snow", name: "Snow" },
  { id: "wind", name: "Wind" }, { id: "fog", name: "Fog" }, { id: "aurora", name: "Aurora" },
  { id: "stars", name: "Stars" }, { id: "water", name: "Water" }, { id: "fireflies", name: "Fireflies" },
];

export function DesktopWorlds() {
  const [world, setWorld] = useState<WorldSettings>({ scene: "paris", ambient: true, layer: "stars" });
  const [status, setStatus] = useState("Choose a scene, then start it behind your desktop icons.");
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    let active = true;
    invoke<WorldSettings>("get_desktop_world_settings").then((value) => active && setWorld(value)).catch((e) => active && setStatus(String(e)));
    let unlisten: (() => void) | undefined;
    listen<string>("nova-world-error", (event) => setStatus(event.payload)).then((off) => { unlisten = off; });
    return () => { active = false; unlisten?.(); };
  }, []);

  async function update(next: WorldSettings) {
    setWorld(next);
    try { await invoke("set_desktop_world_settings", next); }
    catch (error) { setStatus(String(error)); }
  }
  async function start() {
    setBusy(true); setStatus("Attaching the world to the Windows desktop…");
    try { await invoke("start_desktop_wallpaper"); setStatus("Live wallpaper is running behind the desktop icons."); }
    catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  }
  async function stop() {
    setBusy(true);
    try { await invoke("stop_desktop_wallpaper"); setStatus("Live wallpaper paused."); }
    catch (error) { setStatus(String(error)); }
    finally { setBusy(false); }
  }
  return <main className="worlds-panel">
    <p className="launcher-kicker">NOVA · DESKTOP WORLDS</p>
    <h1>Choose your atmosphere</h1>
    <p className="launcher-description">Animated worlds run locally behind your desktop icons. Lighting follows your Windows clock, and Zen Garden adds softly drifting butterflies. NOVA does not read the screen or watch background input.</p>
    <h2>World</h2>
    <div className="world-scene-grid">{scenes.map((scene) => <button key={scene.id} type="button" aria-pressed={world.scene === scene.id} onClick={() => void update({ ...world, scene: scene.id })}>{scene.name}</button>)}</div>
    <section className="world-setting-row"><span><strong>Ambient mode</strong><small>Layer a gentle atmosphere over the scene.</small></span><input type="checkbox" checked={world.ambient} onChange={(e) => void update({ ...world, ambient: e.target.checked })} aria-label="Ambient mode" /></section>
    <h2>Atmosphere</h2>
    <div className="world-layer-grid">{layers.map((layer) => <button key={layer.id} type="button" aria-pressed={world.layer === layer.id} onClick={() => void update({ ...world, layer: layer.id })}>{layer.name}</button>)}</div>
    <div className="world-actions"><button type="button" className="world-start" disabled={busy} onClick={() => void start()}>Start live wallpaper</button><button type="button" disabled={busy} onClick={() => void stop()}>Pause</button></div>
    <p className="launcher-status" role="status">{status}</p>
    <p className="launcher-note">Saved on this PC · no idle monitoring · use NOVA’s tray to pause or quit</p>
  </main>;
}

const palettes: Record<Scene, [string, string, string]> = {
  paris: ["#081427", "#324e78", "#f7a36b"], neon: ["#090e2b", "#412e79", "#43e9eb"],
  frozen: ["#0c1e30", "#829fae", "#dff5ff"], tropical: ["#081d35", "#8d5b70", "#ffb16f"],
  hq: ["#071426", "#203b65", "#47d7f1"], zen: ["#11252a", "#537770", "#e8bb86"],
};

const sceneArt: Record<Scene, string> = {
  paris: new URL("./assets/world-paris.jpg", import.meta.url).href,
  neon: new URL("./assets/world-neon.jpg", import.meta.url).href,
  frozen: new URL("./assets/world-frozen.jpg", import.meta.url).href,
  tropical: new URL("./assets/world-tropical.jpg", import.meta.url).href,
  hq: new URL("./assets/world-headquarters.jpg", import.meta.url).href,
  zen: new URL("./assets/world-zen.jpg", import.meta.url).href,
};
const sceneImages = Object.fromEntries(Object.entries(sceneArt).map(([scene, src]) => { const image = new Image(); image.src = src; return [scene, image]; })) as Record<Scene, HTMLImageElement>;

export function WallpaperCanvas() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const worldRef = useRef<WorldSettings>({ scene: "paris", ambient: true, layer: "stars" });
  const [ready, setReady] = useState(false);
  useEffect(() => {
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    invoke<WorldSettings>("get_desktop_world_settings").then((value) => { if (!cancelled) { worldRef.current = value; setReady(true); } }).catch(console.error);
    listen<WorldSettings>("nova-world-settings", (event) => { worldRef.current = event.payload; setReady(true); }).then((off) => { if (cancelled) off(); else unlisten = off; });
    return () => { cancelled = true; unlisten?.(); };
  }, []);

  useEffect(() => {
    const canvas = canvasRef.current, ctx = canvas?.getContext("2d", { alpha: false });
    if (!canvas || !ctx || !ready) return;
    let frame = 0, last = 0, width = 0, height = 0, running = false;
    const resize = () => {
      const dpr = Math.min(1, window.devicePixelRatio || 1);
      width = window.innerWidth; height = window.innerHeight;
      canvas.width = Math.max(1, Math.round(width * dpr)); canvas.height = Math.max(1, Math.round(height * dpr));
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    };
    const draw = (now: number) => {
      if (!running || document.hidden) { running = false; frame = 0; return; }
      frame = requestAnimationFrame(draw);
      if (now - last < 33) return;
      last = now;
      const { scene, ambient, layer } = worldRef.current;
      const [top, middle, glow] = palettes[scene]; const t = now / 1000; const horizon = height * .67;
      const image = sceneImages[scene];
      if (image.complete && image.naturalWidth) drawWorldPhoto(ctx, image, width, height, t, scene === "zen" ? 330 : undefined);
      else { const sky = ctx.createLinearGradient(0, 0, 0, height); sky.addColorStop(0, top); sky.addColorStop(.58, middle); sky.addColorStop(1, "#090d18"); ctx.fillStyle = sky; ctx.fillRect(0, 0, width, height); }
      drawLocalClockLighting(ctx, width, height);
      if (scene === "zen") drawZenButterflies(ctx, t, width, height);
      if (ambient && layer !== "none") drawLayer(ctx, layer, t, width, height, horizon, glow);
      const shade = ctx.createLinearGradient(0,0,0,height); shade.addColorStop(0,"#02040b18"); shade.addColorStop(1,"#02040b99"); ctx.fillStyle=shade;ctx.fillRect(0,0,width,height);
    };
    const syncVisibility = () => {
      if (document.hidden) {
        running = false;
        if (frame) cancelAnimationFrame(frame);
        frame = 0;
      } else if (!running) {
        running = true;
        frame = requestAnimationFrame(draw);
      }
    };
    resize(); document.addEventListener("visibilitychange", syncVisibility);
    window.addEventListener("resize", resize); syncVisibility();
    return () => { running = false; if (frame) cancelAnimationFrame(frame); document.removeEventListener("visibilitychange", syncVisibility); window.removeEventListener("resize", resize); };
  }, [ready]);
  return <main className="desktop-wallpaper"><canvas ref={canvasRef} aria-hidden="true" /></main>;
}

function drawLocalClockLighting(ctx: CanvasRenderingContext2D, width: number, height: number) {
  const hour = new Date().getHours() + new Date().getMinutes() / 60;
  let tint = "rgba(0,0,0,0)";
  if (hour >= 5 && hour < 8) tint = "rgba(255,170,98,.10)";
  else if (hour >= 16 && hour < 18) tint = "rgba(255,154,76,.12)";
  else if (hour >= 18 && hour < 20) tint = "rgba(71,80,146,.18)";
  else if (hour >= 20 || hour < 5) tint = "rgba(8,18,48,.34)";
  ctx.fillStyle = tint;
  ctx.fillRect(0, 0, width, height);
}

function drawWorldPhoto(ctx: CanvasRenderingContext2D, image: HTMLImageElement, width: number, height: number, time: number, cropHeight?: number) {
  const sourceHeight = Math.min(image.naturalHeight, cropHeight ?? image.naturalHeight);
  const scale = Math.max(width / image.naturalWidth, height / sourceHeight);
  const zoom = 1.035 + Math.cos(time * .035) * .008;
  const drawWidth = image.naturalWidth * scale * zoom, drawHeight = sourceHeight * scale * zoom;
  const horizontalTravel = Math.max(0, drawWidth - width) * .3;
  const cameraX = Math.sin(time * .045) * horizontalTravel;
  ctx.save(); ctx.beginPath(); ctx.rect(0, 0, width, height); ctx.clip();
  ctx.drawImage(image, 0, 0, image.naturalWidth, sourceHeight, (width - drawWidth) / 2 - cameraX, (height - drawHeight) / 2, drawWidth, drawHeight);
  const vignette = ctx.createRadialGradient(width * .5, height * .45, height * .16, width * .5, height * .45, Math.max(width, height) * .78);
  vignette.addColorStop(0, "rgba(0,0,0,0)"); vignette.addColorStop(1, "rgba(0,5,14,.3)"); ctx.fillStyle = vignette; ctx.fillRect(0, 0, width, height); ctx.restore();
}
function drawLayer(ctx: CanvasRenderingContext2D, layer: Layer, t: number, w: number, h: number, horizon: number, glow: string) {
  const count = Math.round(Math.min(140, w*h/18000));
  if (layer === "stars" || layer === "aurora") {
    ctx.fillStyle="#e8f4ff";for(let i=0;i<count;i++){const x=(i*7919%997)/997*w,y=(i*3571%613)/997*h*.72,a=.25+.65*(.5+.5*Math.sin(t+i));ctx.globalAlpha=a;ctx.fillRect(x,y,1.6,1.6);}ctx.globalAlpha=1;
  }
  if (layer === "snow" || layer === "rain") {
    ctx.strokeStyle=layer==="snow"?"#e9f7ffbb":"#9bcbe477";ctx.lineWidth=layer==="snow"?2:1;
    for(let i=0;i<count;i++){const x=(i*97%997)/997*w+Math.sin(t*.7+i)*8,y=(t*(layer==="snow"?18:115)+i*41)%(h+20);ctx.beginPath();if(layer==="snow")ctx.arc(x,y,1.3+(i%3),0,Math.PI*2);else{ctx.moveTo(x,y);ctx.lineTo(x-5,y+14);}ctx.stroke();}
  }
  if (layer === "fog") { const g=ctx.createLinearGradient(0,horizon*.8,0,h);g.addColorStop(0,"#c7e2ef00");g.addColorStop(1,"#c7e2ef55");ctx.fillStyle=g;ctx.fillRect(0,horizon*.8,w,h); }
  if (layer === "aurora" || layer === "wind") { ctx.save();ctx.globalAlpha=.22;ctx.strokeStyle=layer==="aurora"?"#66ffd6":glow;ctx.lineWidth=20;ctx.beginPath();ctx.moveTo(0,h*.2);ctx.bezierCurveTo(w*.25,h*(.04+Math.sin(t)*.05),w*.72,h*.4,w,h*.17);ctx.stroke();ctx.restore(); }
  if (layer === "water") { ctx.strokeStyle="#a5e9ff88";for(let i=0;i<5;i++){const x=(t*20+i*w/5)%w;ctx.beginPath();ctx.ellipse(x,horizon+h*.12,18+i*3,3,0,0,Math.PI*2);ctx.stroke();} }
  if (layer === "fireflies") { ctx.save();ctx.shadowColor="#d5ff97";ctx.shadowBlur=12;for(let i=0;i<18;i++){const x=(i*139%997)/997*w+Math.sin(t+i)*10,y=horizon-18-(i*43%90);ctx.fillStyle=`rgba(210,255,157,${.25+.6*(.5+.5*Math.sin(t*3+i))})`;ctx.beginPath();ctx.arc(x,y,2,0,Math.PI*2);ctx.fill();}ctx.restore(); }
}
