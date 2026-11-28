import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { POWER_TYPES } from "./types";

type PowerEffect = "rain" | "fire" | "snow" | "web" | "mask" | "lightning" | "tether" | "clear";
type DesktopMaskSettings = { x: number; y: number; width: number; height: number; style: "frost" | "dim" | "ember" | "web" };
type TetherSegment = { from_x: number; from_y: number; to_x: number; to_y: number };
const DEFAULT_MASK: DesktopMaskSettings = { x: .2, y: .15, width: .6, height: .7, style: "frost" };
const RENDERED_POWERS = ["rain", "fire", "snow", "web", "mask", "lightning"] as const;

function isPowerEffect(value: string): value is PowerEffect {
  return value === "clear" || value === "tether" || RENDERED_POWERS.some((power) => power === value && (POWER_TYPES as readonly string[]).includes(power));
}

export function PowerOverlay({ initialEffect }: { initialEffect: string }) {
  const [effectState, setEffect] = useState({ type: initialEffect, revision: 0 });
  const [mask, setMask] = useState(DEFAULT_MASK);
  const [tether, setTether] = useState<TetherSegment | null>(null);
  const [cast, setCast] = useState<TetherSegment | null>(null);
  useEffect(() => {
    let cancelled = false;
    let revision = 0;
    let unlisten: (() => void) | null = null;
    const syncCast = (effect: string) => {
      if (["fire", "snow", "web", "lightning"].includes(effect)) {
        invoke<TetherSegment | null>("get_current_cast_segment").then((segment) => { if (!cancelled) setCast(segment); }).catch(console.error);
      } else setCast(null);
    };
    listen<string>("nova-power", (event) => {
      revision++;
      setEffect((current) => ({ type: event.payload, revision: current.revision + 1 }));
      syncCast(event.payload);
    }).then(async (stop) => {
      if (cancelled) { stop(); return; }
      unlisten = stop;
      try {
        const active = await invoke<string | null>("get_current_power");
        if (!cancelled && revision === 0 && active) {
          setEffect({ type: active, revision: 0 });
          syncCast(active);
        }
      } catch (error) { console.error(error); }
    }).catch(console.error);
    return () => { cancelled = true; unlisten?.(); };
  }, []);
  useEffect(() => {
    if (effectState.type !== "mask") return;
    let cancelled = false;
    invoke<DesktopMaskSettings>("get_desktop_visual_mask_settings")
      .then((value) => { if (!cancelled) setMask(value); })
      .catch(console.error);
    return () => { cancelled = true; };
  }, [effectState.type, effectState.revision]);
  useEffect(() => {
    if (effectState.type !== "tether") { setTether(null); return; }
    let cancelled = false;
    invoke<TetherSegment | null>("get_current_tether")
      .then((segment) => { if (!cancelled) setTether(segment); })
      .catch(console.error);
    return () => { cancelled = true; };
  }, [effectState.type, effectState.revision]);
  return <PowerCanvas effect={effectState.type} revision={effectState.revision} mask={mask} tether={tether} cast={cast} />;
}

function PowerCanvas({ effect, revision, mask, tether, cast }: { effect: string; revision: number; mask: DesktopMaskSettings; tether: TetherSegment | null; cast: TetherSegment | null }) {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const safeEffect: PowerEffect = isPowerEffect(effect) ? effect : "clear";

  useEffect(() => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    let frame = 0;
    const started = performance.now();
    let width = 0;
    let height = 0;
    const flakes = Array.from({ length: 180 }, () => ({
      x: Math.random(), y: Math.random(), r: 1 + Math.random() * 3,
      speed: 0.000025 + Math.random() * 0.00009,
      drift: (Math.random() - 0.5) * 0.00004,
    }));
    const embers = Array.from({ length: 130 }, () => ({
      x: Math.random(), y: Math.random(), r: 2 + Math.random() * 9,
      speed: 0.00004 + Math.random() * 0.00013,
      phase: Math.random() * Math.PI * 2,
    }));
    const resize = () => {
      width = window.innerWidth;
      height = window.innerHeight;
      canvas.width = Math.round(width);
      canvas.height = Math.round(height);
      ctx.setTransform(1, 0, 0, 1, 0, 0);
    };
    resize();
    window.addEventListener("resize", resize);

    const tick = (time: number) => {
      const age = time - started;
      ctx.clearRect(0, 0, width, height);
      if (safeEffect === "clear") return;
      if (safeEffect === "rain") {
        const fade = Math.min(1, age / 350) * Math.max(0, 1 - Math.max(0, age - 7600) / 2300);
        ctx.save();
        ctx.fillStyle = `rgba(17,48,83,${.14 * fade})`; ctx.fillRect(0, 0, width, height);
        ctx.strokeStyle = `rgba(190,229,255,${.52 * fade})`; ctx.lineWidth = 1;
        for (let i = 0; i < 190; i++) {
          const x = ((i * 7919 + Math.sin(age * .002 + i) * 18) % 997) / 997 * width;
          const y = (age * (.18 + (i % 7) * .012) + i * 67) % (height + 30);
          ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x - 4, y + 14 + (i % 5) * 2); ctx.stroke();
        }
        ctx.restore();
      } else if (safeEffect === "fire") {
        const fade = Math.min(1, age / 500) * Math.max(0, 1 - age / 9000);
        ctx.save(); ctx.globalAlpha = fade;
        const fromX = cast?.from_x ?? width * .18, fromY = cast?.from_y ?? height * .78;
        const impactX = cast?.to_x ?? width * .76, impactY = cast?.to_y ?? height * .27;
        const direction = Math.atan2(impactY - fromY, impactX - fromX);
        if (age < 1650) {
          if (age < 350) {
            const charge = .82 + .18 * Math.sin(age * .04);
            drawFlameBall(ctx, fromX, fromY, (27 + charge * 10) * charge, direction, age);
          } else {
            const travel = Math.min(1, (age - 350) / 880);
            const x = fromX + (impactX - fromX) * travel;
            const y = fromY + (impactY - fromY) * travel - Math.sin(travel * Math.PI) * height * .13;
            const trail = Math.min(1, travel * 1.35);
            for (let i = 0; i < 9; i++) {
              const t = Math.max(0, travel - (i + 1) * .024);
              const px = fromX + (impactX - fromX) * t;
              const py = fromY + (impactY - fromY) * t - Math.sin(t * Math.PI) * height * .13;
              const r = (18 - i * 1.4) * trail;
              const spark = .55 + .45 * Math.sin(age * .035 + i * 2.4);
              const particle = ctx.createRadialGradient(px, py, 0, px, py, r * spark);
              particle.addColorStop(0, "rgba(255,247,185,.95)");
              particle.addColorStop(.28, "rgba(255,174,48,.8)");
              particle.addColorStop(1, "rgba(255,54,9,0)");
              ctx.fillStyle = particle; ctx.beginPath(); ctx.arc(px, py, r, 0, Math.PI * 2); ctx.fill();
            }
            const size = Math.min(width, height) * (.075 + .012 * Math.sin(age * .025));
            drawFlameBall(ctx, x, y, size, direction, age);
          }
        }
        if (age > 1180 && age < 2200) {
          const impact = Math.min(1, (age - 1180) / 120);
          const ring = (age - 1180) * .34;
          ctx.save(); ctx.globalAlpha = Math.max(0, 1 - (age - 1180) / 1050);
          ctx.strokeStyle = "rgba(255,204,120,.85)"; ctx.shadowColor = "#ff6328"; ctx.shadowBlur = 24;
          ctx.lineWidth = 4 * (1 - impact * .45); ctx.beginPath(); ctx.arc(impactX, impactY, ring, 0, Math.PI * 2); ctx.stroke();
          ctx.restore();
        }
        const glow = ctx.createLinearGradient(0, height, 0, height * 0.4);
        glow.addColorStop(0, "rgba(255,75,12,.45)"); glow.addColorStop(.35, "rgba(255,104,10,.16)"); glow.addColorStop(1, "rgba(255,75,12,0)");
        ctx.fillStyle = glow; ctx.fillRect(0, 0, width, height);
        for (const p of embers) {
          p.y -= p.speed * 16; if (p.y < -.03) { p.y = 1 + Math.random() * .08; p.x = Math.random(); }
          const x = (p.x + Math.sin(age * .001 + p.phase) * .012) * width;
          const y = p.y * height; const radius = p.r * (0.45 + p.y) * (1 + Math.sin(age * .006 + p.phase) * .18);
          const flame = ctx.createRadialGradient(x,y,0,x,y,radius);
          flame.addColorStop(0,"rgba(255,245,155,.95)"); flame.addColorStop(.3,"rgba(255,130,24,.8)"); flame.addColorStop(1,"rgba(235,32,10,0)");
          ctx.fillStyle=flame;ctx.beginPath();ctx.arc(x,y,radius,0,Math.PI*2);ctx.fill();
        }
        ctx.restore();
      } else if (safeEffect === "snow") {
        const flight = Math.min(1, age / 1100);
        const sx = cast?.from_x ?? width * .5, sy = cast?.from_y ?? height * .86;
        const tx = cast?.to_x ?? width * .53, ty = cast?.to_y ?? height * .32;
        if (age < 1300) {
          const x = sx + (tx - sx) * flight, y = sy + (ty - sy) * flight;
          const radius = 10 + flight * Math.min(width, height) * .10;
          const orb = ctx.createRadialGradient(x-radius*.3,y-radius*.35,1,x,y,radius);
          orb.addColorStop(0,"#ffffff"); orb.addColorStop(.35,"#bdf7ff"); orb.addColorStop(.8,"#51bce9"); orb.addColorStop(1,"rgba(68,155,255,0)");
          ctx.fillStyle=orb;ctx.beginPath();ctx.arc(x,y,radius,0,Math.PI*2);ctx.fill();
        }
        const life = Math.max(0, 1 - Math.max(0, age - 1400) / 8500);
        ctx.fillStyle=`rgba(78,185,255,${.12 * life})`;ctx.fillRect(0,0,width,height);
        ctx.fillStyle=`rgba(214,248,255,${.13 * life})`;
        for (const p of flakes) {
          p.y += p.speed * 16; p.x += p.drift * 16;
          if (p.y > 1.02) { p.y = -.02; p.x = Math.random(); }
          if (p.x < -.02) p.x = 1.02; if (p.x > 1.02) p.x = -.02;
          ctx.beginPath();ctx.arc(p.x*width,p.y*height,p.r,0,Math.PI*2);ctx.fill();
        }
      } else if (safeEffect === "web") {
        const fromX = cast?.from_x ?? width * .08, fromY = cast?.from_y ?? height * .88;
        const toX = cast?.to_x ?? width * .9, toY = cast?.to_y ?? height * .12;
        const flight = Math.min(1, age / 720);
        const x = fromX + (toX - fromX) * flight, y = fromY + (toY - fromY) * flight;
        if (age < 760) {
          ctx.save();
          const fade = Math.min(1, Math.max(0, 1 - age / 900));
          ctx.globalAlpha = fade;
          ctx.strokeStyle = "rgba(1,8,18,.46)"; ctx.lineWidth = 4;
          ctx.beginPath(); ctx.moveTo(fromX + 1, fromY + 2); ctx.lineTo(x + 1, y + 2); ctx.stroke();
          ctx.strokeStyle = "rgba(218,243,255,.88)"; ctx.lineWidth = 1.8; ctx.shadowColor = "#90dcff"; ctx.shadowBlur = 11;
          ctx.beginPath(); ctx.moveTo(fromX, fromY); ctx.lineTo(x, y); ctx.stroke();
          const silk = ctx.createRadialGradient(x, y, 0, x, y, 17);
          silk.addColorStop(0, "rgba(255,255,255,.98)"); silk.addColorStop(.3, "rgba(190,239,255,.82)"); silk.addColorStop(1, "rgba(115,190,246,0)");
          ctx.fillStyle = silk; ctx.beginPath(); ctx.arc(x, y, 17, 0, Math.PI * 2); ctx.fill(); ctx.restore();
        }
        if (age >= 620) {
          const spread = Math.min(1, (age - 620) / 520);
          const fade = Math.max(0, 1 - Math.max(0, age - 1450) / 720);
          ctx.save(); ctx.globalAlpha = fade;
          drawNaturalWeb(ctx, width, height, spread, age, toX, toY, Math.min(112, Math.min(width, height) * .2));
          ctx.restore();
        }
      } else if (safeEffect === "lightning") {
        // Charge, strike, then let the branching arc and blue-white flash decay.
        const charge = Math.min(1, age / 900);
        const pulse = age < 900 ? .10 + .16 * (0.5 + .5 * Math.sin(age / 70)) : Math.max(0, 1 - (age - 900) / 1300) * (Math.sin(age / 45) > .15 ? .45 : .08);
        ctx.fillStyle = `rgba(138,220,255,${pulse})`;
        ctx.fillRect(0, 0, width, height);
        const startX = cast?.from_x ?? width * .5, startY = cast?.from_y ?? height * .78;
        const endX = cast?.to_x ?? width * .65, endY = cast?.to_y ?? height * .12;
        if (age < 1700) {
          const progress = Math.min(1, Math.max(0, (age - 600) / 360));
          const points: Array<[number, number]> = [[startX, startY]];
          for (let i = 1; i < 12; i++) {
            const t = i / 12;
            points.push([startX + (endX - startX) * t + Math.sin(i * 17.3) * width * .025, startY + (endY - startY) * t]);
          }
          points.push([endX, endY]);
          ctx.save(); ctx.globalAlpha = charge * progress; ctx.lineJoin = "round";
          for (const [color, blur, lineWidth] of [["#168cff", 26, 9], ["#69dfff", 14, 4], ["#f3ffff", 5, 1.7]] as const) {
            ctx.strokeStyle = color; ctx.shadowColor = color; ctx.shadowBlur = blur; ctx.lineWidth = lineWidth;
            ctx.beginPath(); ctx.moveTo(...points[0]); points.slice(1).forEach(([x, y]) => ctx.lineTo(x, y)); ctx.stroke();
          }
          // Short secondary branches fork from the main strike.
          ctx.strokeStyle = "rgba(161,235,255,.9)"; ctx.shadowColor = "#70dfff"; ctx.shadowBlur = 10; ctx.lineWidth = 2;
          for (const at of [3, 6, 9]) { const [x, y] = points[at]; ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x + (at % 2 ? -1 : 1) * width * .10, y - height * .07); ctx.stroke(); }
          ctx.restore();
        }
      } else if (safeEffect === "tether") {
        if (tether) {
          const x1 = tether.from_x, y1 = tether.from_y, x2 = tether.to_x, y2 = tether.to_y;
          const dx = x2 - x1, dy = y2 - y1;
          const length = Math.max(1, Math.hypot(dx, dy));
          const curve = Math.min(100, length * .12);
          const cx = (x1 + x2) * .5 - (dy / length) * curve;
          const cy = (y1 + y2) * .5 + (dx / length) * curve;
          const fade = Math.min(1, age / 120) * Math.max(0, 1 - Math.max(0, age - 1650) / 900);
          ctx.save(); ctx.globalAlpha = fade; ctx.lineCap = "round";
          ctx.beginPath(); ctx.moveTo(x1, y1); ctx.quadraticCurveTo(cx, cy, x2, y2);
          ctx.strokeStyle = "rgba(22,131,255,.42)"; ctx.lineWidth = 20; ctx.shadowColor = "#158dff"; ctx.shadowBlur = 28; ctx.stroke();
          ctx.strokeStyle = "rgba(77,214,255,.88)"; ctx.lineWidth = 5; ctx.shadowColor = "#78edff"; ctx.shadowBlur = 18; ctx.stroke();
          ctx.strokeStyle = "rgba(255,255,255,.95)"; ctx.lineWidth = 1.4; ctx.shadowBlur = 8; ctx.stroke();
          const progress = Math.min(1, age / 1450);
          const pointX = (1-progress)*(1-progress)*x1 + 2*(1-progress)*progress*cx + progress*progress*x2;
          const pointY = (1-progress)*(1-progress)*y1 + 2*(1-progress)*progress*cy + progress*progress*y2;
          const orb = ctx.createRadialGradient(pointX, pointY, 0, pointX, pointY, 30);
          orb.addColorStop(0, "rgba(255,255,255,1)"); orb.addColorStop(.16, "rgba(163,249,255,.98)");
          orb.addColorStop(.48, "rgba(49,164,255,.65)"); orb.addColorStop(1, "rgba(30,109,255,0)");
          ctx.fillStyle = orb; ctx.beginPath(); ctx.arc(pointX, pointY, 30, 0, Math.PI * 2); ctx.fill();
          for (let i = 0; i < 16; i++) {
            const p = (progress - i * .012 + 1) % 1;
            const tx = (1-p)*(1-p)*x1 + 2*(1-p)*p*cx + p*p*x2;
            const ty = (1-p)*(1-p)*y1 + 2*(1-p)*p*cy + p*p*y2;
            ctx.fillStyle = `rgba(156,238,255,${Math.max(0,.72-i*.043)})`;
            ctx.beginPath(); ctx.arc(tx, ty, Math.max(1, 4-i*.17), 0, Math.PI*2); ctx.fill();
          }
          ctx.restore();
        }
      } else if (safeEffect === "mask") {
        const x=mask.x*width,y=mask.y*height,w=mask.width*width,h=mask.height*height;
        ctx.save();ctx.beginPath();ctx.rect(x,y,w,h);ctx.clip();
        if(mask.style==="dim") { ctx.fillStyle="rgba(2,8,20,.76)";ctx.fillRect(x,y,w,h); }
        else if(mask.style==="ember") {
          const glow=ctx.createRadialGradient(x+w*.5,y+h*.6,0,x+w*.5,y+h*.6,Math.max(w,h)*.8);glow.addColorStop(0,"rgba(255,106,27,.42)");glow.addColorStop(1,"rgba(91,12,4,.78)");ctx.fillStyle=glow;ctx.fillRect(x,y,w,h);
          for(let i=0;i<90;i++){const px=x+(i*7919%997)/997*w,py=y+(i*3511%991)/991*h,agePulse=.45+.35*Math.sin(i+revision);ctx.fillStyle=`rgba(255,202,109,${agePulse})`;ctx.beginPath();ctx.arc(px,py,1+(i%3),0,Math.PI*2);ctx.fill();}
        } else if(mask.style==="web") {
          ctx.fillStyle="rgba(7,20,43,.28)";ctx.fillRect(x,y,w,h);ctx.strokeStyle="rgba(198,235,255,.8)";ctx.lineWidth=1.2;ctx.shadowColor="#70cfff";ctx.shadowBlur=12;
          const cx=x+w*.5,cy=y+h*.5,radius=Math.max(w,h);
          for(let ray=0;ray<14;ray++){const a=ray*Math.PI*2/14;ctx.beginPath();ctx.moveTo(cx,cy);ctx.lineTo(cx+Math.cos(a)*radius,cy+Math.sin(a)*radius);ctx.stroke();}
          for(let ring=1;ring<=9;ring++){ctx.beginPath();for(let ray=0;ray<=14;ray++){const a=ray*Math.PI*2/14,r=radius*ring/9*(1+.018*Math.sin(ray*4+ring)),px=cx+Math.cos(a)*r,py=cy+Math.sin(a)*r;if(ray===0)ctx.moveTo(px,py);else ctx.lineTo(px,py);}ctx.stroke();}
        } else {
          const wash=ctx.createLinearGradient(x,y,x+w,y+h);wash.addColorStop(0,"rgba(157,221,255,.12)");wash.addColorStop(.55,"rgba(218,247,255,.56)");wash.addColorStop(1,"rgba(106,188,235,.32)");ctx.fillStyle=wash;ctx.fillRect(x,y,w,h);
          ctx.strokeStyle="rgba(245,253,255,.72)";ctx.lineWidth=2;ctx.shadowColor="#d8f6ff";ctx.shadowBlur=18;
          for(let i=0;i<34;i++){const px=x+((i*97)%997)/997*w,py=y+((i*173)%991)/991*h,r=4+(i%5)*4;ctx.beginPath();ctx.moveTo(px-r,py);ctx.lineTo(px,py-r);ctx.lineTo(px+r,py);ctx.lineTo(px,py+r);ctx.closePath();ctx.stroke();}
        }
        ctx.restore();
      }
      // Keep animation running only through the cast and compact impact-web fade.
      if ((safeEffect === "web" && age >= 2200) || safeEffect === "mask" || (safeEffect === "tether" && age > 2750) || age > 10000) return;
      frame = requestAnimationFrame(tick);
    };
    frame = requestAnimationFrame(tick);
    return () => { cancelAnimationFrame(frame); window.removeEventListener("resize", resize); };
  }, [safeEffect, revision, mask, tether, cast]);

  return <canvas ref={canvasRef} className="power-canvas" aria-label={`NOVA ${safeEffect} desktop effect`} />;
}

function drawFlameBall(ctx: CanvasRenderingContext2D, x: number, y: number, radius: number, direction: number, time: number) {
  ctx.save(); ctx.translate(x, y); ctx.rotate(direction);
  const pulse = .9 + .1 * Math.sin(time * .035);
  const aura = ctx.createRadialGradient(0, 0, radius * .08, 0, 0, radius * 2.35);
  aura.addColorStop(0, "rgba(255,244,183,.9)"); aura.addColorStop(.22, "rgba(255,157,35,.65)");
  aura.addColorStop(.58, "rgba(255,63,13,.3)"); aura.addColorStop(1, "rgba(255,38,4,0)");
  ctx.fillStyle = aura; ctx.beginPath(); ctx.arc(0, 0, radius * 2.35, 0, Math.PI * 2); ctx.fill();

  for (let i = 0; i < 7; i++) {
    const side = (i - 3) / 3;
    const flicker = .72 + .28 * Math.sin(time * .028 + i * 2.1);
    ctx.beginPath(); ctx.moveTo(-radius * .42, side * radius * .45);
    ctx.bezierCurveTo(-radius * 1.25, side * radius * .7, -radius * (1.2 + .22*flicker), side * radius * .13 - radius * .52, -radius * (1.95 + .38*flicker), side * radius * .12);
    ctx.bezierCurveTo(-radius * 1.22, -side * radius * .18 - radius * .35, -radius * .72, -side * radius * .7, radius * .1, -side * radius * .42);
    const tongue = ctx.createLinearGradient(-radius*2.3, 0, radius*.4, 0);
    tongue.addColorStop(0, "rgba(255,49,8,0)"); tongue.addColorStop(.48, "rgba(255,92,14,.72)"); tongue.addColorStop(1, "rgba(255,239,152,.9)");
    ctx.fillStyle = tongue; ctx.shadowColor = "#ff5a12"; ctx.shadowBlur = radius*.28; ctx.fill();
  }

  const body = ctx.createRadialGradient(-radius*.18, -radius*.22, radius*.05, 0, 0, radius*1.05);
  body.addColorStop(0, "#fffde2"); body.addColorStop(.22, "#fff2a3"); body.addColorStop(.48, "#ffc13d");
  body.addColorStop(.72, "#ff5d13"); body.addColorStop(1, "rgba(219,31,8,0)");
  ctx.fillStyle = body; ctx.shadowColor = "#ff8b1b"; ctx.shadowBlur = radius*.55*pulse;
  ctx.beginPath(); ctx.ellipse(0, 0, radius*1.05, radius*.82, 0, 0, Math.PI*2); ctx.fill();
  ctx.strokeStyle = "rgba(255,246,190,.85)"; ctx.lineWidth = Math.max(1, radius*.045); ctx.shadowColor = "#fff0a3"; ctx.shadowBlur = radius*.25;
  ctx.beginPath(); ctx.ellipse(-radius*.08, 0, radius*.67, radius*.51, -.08, -.92, 1.18); ctx.stroke();
  for (let i = 0; i < 9; i++) {
    const a = time*.012 + i * Math.PI*2/9, d = radius*(.82 + .45*((i*7)%5)/5);
    const sx = Math.cos(a)*d, sy = Math.sin(a)*d*.7, r = radius*(.035 + (i%3)*.016);
    ctx.fillStyle = i%3===0 ? "#fff6c3" : "#ff9b28"; ctx.globalAlpha = .55 + .4*Math.sin(time*.02+i);
    ctx.beginPath(); ctx.arc(sx, sy, r, 0, Math.PI*2); ctx.fill();
  }
  ctx.restore();
}

export function drawNaturalWeb(ctx: CanvasRenderingContext2D, width: number, height: number, progress: number, time: number, centerX = width * .53, centerY = height * .38, maxRadius = Number.POSITIVE_INFINITY) {
  const cx = centerX, cy = centerY;
  const radius = Math.min(maxRadius, Math.hypot(width * .62, height * .72) * progress);
  const rays = 15;
  const anchors = Array.from({ length: rays }, (_, i) => {
    const angle = (i / rays) * Math.PI * 2 - Math.PI * .5 + Math.sin(i * 4.73) * .16;
    const length = radius * (.62 + .36 * (.5 + .5 * Math.sin(i * 7.13 + 1.4)));
    return { angle, length };
  });
  const pointOnRay = (index: number, distance: number) => {
    const anchor = anchors[(index + rays) % rays];
    const a = anchor.angle;
    const curve = Math.sin(index * 2.31 + distance * 5.7) * radius * .018 * distance;
    return {
      x: cx + Math.cos(a) * anchor.length * distance - Math.sin(a) * curve,
      y: cy + Math.sin(a) * anchor.length * distance + Math.cos(a) * curve,
    };
  };

  ctx.save();
  ctx.lineCap = "round";
  ctx.lineJoin = "round";
  // Deep, soft shadow below the silk gives fine strands separation from bright windows.
  ctx.strokeStyle = "rgba(1,8,18,.34)"; ctx.lineWidth = 3.2; ctx.shadowBlur = 0;
  for (let ray = 0; ray < rays; ray++) {
    const end = pointOnRay(ray, 1);
    ctx.beginPath(); ctx.moveTo(cx + 1, cy + 2); ctx.lineTo(end.x + 1, end.y + 2); ctx.stroke();
  }
  // Radial spokes, with slightly curved pull between irregular anchor points.
  ctx.strokeStyle = "rgba(218,242,255,.74)"; ctx.lineWidth = 1.15; ctx.shadowColor = "#acdfff"; ctx.shadowBlur = 5;
  for (let ray = 0; ray < rays; ray++) {
    const end = pointOnRay(ray, 1);
    const mid = pointOnRay(ray, .52);
    const sway = Math.sin(ray * 5.4) * radius * .052;
    ctx.beginPath(); ctx.moveTo(cx, cy);
    ctx.quadraticCurveTo(mid.x - Math.sin(anchors[ray].angle) * sway, mid.y + Math.cos(anchors[ray].angle) * sway, end.x, end.y);
    ctx.stroke();
  }
  // Cross threads sag between neighboring spokes like tensioned silk, not perfect circles.
  ctx.lineWidth = .8; ctx.shadowBlur = 3;
  for (let band = 1; band <= 13; band++) {
    const bandProgress = Math.max(0, Math.min(1, (progress - band / 14 * .48) / .52));
    if (!bandProgress) continue;
    for (let ray = 0; ray < rays; ray++) {
      if ((band * 5 + ray * 3) % 19 === 0) continue;
      const d = Math.max(.06, Math.min(.98, band / 14 + Math.sin(ray * 1.7 + band * .73) * .026));
      const p0 = pointOnRay(ray, d * bandProgress);
      const p1 = pointOnRay(ray + 1, d * bandProgress);
      const sag = radius * (.012 + band * .001) * (1 + .3 * Math.sin(ray * 2.5 + band)) * bandProgress;
      const midX = (p0.x + p1.x) * .5, midY = (p0.y + p1.y) * .5 + sag;
      ctx.strokeStyle = band % 3 === 0 ? "rgba(244,250,255,.68)" : "rgba(184,222,246,.50)";
      ctx.beginPath(); ctx.moveTo(p0.x, p0.y); ctx.quadraticCurveTo(midX, midY, p1.x, p1.y); ctx.stroke();
    }
  }
  // A few silk catches and dew beads make the web legible at desktop scale.
  ctx.shadowColor = "#b9eaff"; ctx.shadowBlur = 10;
  for (let i = 0; i < 9; i++) {
    const p = pointOnRay(i * 2 - 2, .36 + (i % 4) * .14);
    const bead = 1.1 + (i % 3) * .55;
    const glint = ctx.createRadialGradient(p.x - bead * .35, p.y - bead * .4, .2, p.x, p.y, bead * 2.1);
    glint.addColorStop(0, "rgba(255,255,255,.96)"); glint.addColorStop(.25, "rgba(196,237,255,.78)"); glint.addColorStop(1, "rgba(130,199,239,0)");
    ctx.fillStyle = glint; ctx.beginPath(); ctx.arc(p.x, p.y, bead * 2.1, 0, Math.PI * 2); ctx.fill();
  }
  // Let the center anchor breathe with a subtle cool glow while the cast settles.
  const pulse = .45 + .18 * Math.sin(time * .008);
  const core = ctx.createRadialGradient(cx, cy, 0, cx, cy, 26);
  core.addColorStop(0, `rgba(220,247,255,${pulse})`); core.addColorStop(1, "rgba(112,197,255,0)");
  ctx.fillStyle = core; ctx.beginPath(); ctx.arc(cx, cy, 26, 0, Math.PI * 2); ctx.fill();
  ctx.restore();
}

