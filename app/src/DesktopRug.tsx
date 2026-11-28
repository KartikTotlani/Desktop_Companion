import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { listen } from "@tauri-apps/api/event";
import { drawNaturalWeb } from "./powers/PowerOverlay";

type CoverStyle = "frost" | "dim" | "ember" | "web" | "rug";
const allowed: CoverStyle[] = ["frost", "dim", "ember", "web", "rug"];

export function DesktopRug({ initialStyle }: { initialStyle: string }) {
  const [style, setStyle] = useState<CoverStyle>(allowed.includes(initialStyle as CoverStyle) ? initialStyle as CoverStyle : "rug");
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    let cancelled = false;
    let off: (() => void) | undefined;
    listen<string>("nova-rug-style", (event) => {
      if (allowed.includes(event.payload as CoverStyle)) setStyle(event.payload as CoverStyle);
    }).then((stop) => { if (cancelled) stop(); else off = stop; });
    return () => { cancelled = true; off?.(); };
  }, []);

  useEffect(() => {
    if (style !== "web") return;
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    const resize = () => {
      const rect = canvas.getBoundingClientRect();
      const dpr = Math.min(1.5, window.devicePixelRatio || 1);
      canvas.width = Math.max(1, Math.round(rect.width * dpr));
      canvas.height = Math.max(1, Math.round(rect.height * dpr));
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, rect.width, rect.height);
      drawNaturalWeb(ctx, rect.width, rect.height, 1, performance.now());
    };
    const observer = new ResizeObserver(resize);
    observer.observe(canvas);
    resize();
    return () => observer.disconnect();
  }, [style]);

  async function close() {
    try { await invoke("close_desktop_rug"); } catch (error) { console.error("Could not close desktop cover:", error); }
  }

  return <main className={`desktop-rug-window cover-${style}`} onMouseDown={(event) => {
    if ((event.target as HTMLElement).closest("button")) return;
    getCurrentWindow().startDragging().catch(console.error);
  }}>
    <section className="desktop-rug-surface" aria-label={`${style} desktop cover`}>
      {style === "web" && <canvas ref={canvasRef} className="desktop-rug-web" aria-hidden="true" />}
      <div className="desktop-rug-label">NOVA · DRAG TO MOVE</div>
      <button type="button" className="desktop-rug-close" title="Clear desktop cover" aria-label="Clear desktop cover" onClick={() => void close()}>×</button>
      {style === "rug" && <div className="desktop-rug-fringe" aria-hidden="true" />}
    </section>
  </main>;
}
