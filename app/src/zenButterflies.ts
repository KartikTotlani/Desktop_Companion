type Point = { x: number; y: number };

const palettes = [
  ["#f7c461", "#d7602e", "#171c24"],
  ["#d9d4a0", "#668d79", "#172525"],
  ["#f3a6a0", "#8d5275", "#251b2a"],
  ["#f5df9a", "#bf7a37", "#2c2119"],
] as const;

/** Draw the garden's softly shaded butterflies without capturing desktop input. */
export function drawZenButterflies(
  ctx: CanvasRenderingContext2D,
  seconds: number,
  width: number,
  height: number,
  attraction?: Point,
) {
  for (let index = 0; index < 5; index++) {
    const phase = seconds * (1.15 + index * 0.08) + index * 2.3;
    const homeX = width * (0.16 + (index * 0.167) % 0.72);
    const homeY = height * (0.38 + (index % 3) * 0.1);
    const home = {
      x: homeX + Math.sin(phase * 0.56) * width * 0.045,
      y: homeY + Math.sin(phase * 0.83) * height * 0.035,
    };
    const orbit = phase + index * 1.7;
    const point = attraction
      ? {
          x: attraction.x + Math.cos(orbit) * (18 + index * 6),
          y: attraction.y + Math.sin(orbit * 1.2) * (11 + index * 3),
        }
      : home;
    const scale = Math.max(0.65, Math.min(width, height) / 430) * (0.62 + (index % 3) * 0.12);
    drawButterfly(ctx, point.x, point.y, scale, phase, palettes[index % palettes.length]);
  }
}

function drawButterfly(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  scale: number,
  phase: number,
  palette: readonly [string, string, string],
) {
  const [light, warm, dark] = palette;
  const flap = 0.3 + Math.abs(Math.sin(phase * 5.2)) * 0.7;
  ctx.save();
  ctx.translate(x, y);
  ctx.rotate(Math.sin(phase * 0.7) * 0.24);
  ctx.scale(scale, scale);
  ctx.globalAlpha = 0.9;
  ctx.shadowColor = "rgba(12, 18, 20, .45)";
  ctx.shadowBlur = 5;
  for (const side of [-1, 1]) {
    ctx.save();
    ctx.scale(side * flap, 1);
    ctx.beginPath();
    ctx.moveTo(0, 0);
    ctx.bezierCurveTo(3, -11, 10, -18, 17, -17);
    ctx.bezierCurveTo(23, -15, 20, -7, 12, -2);
    ctx.bezierCurveTo(20, 1, 18, 9, 12, 11);
    ctx.bezierCurveTo(7, 12, 3, 6, 0, 3);
    const gradient = ctx.createLinearGradient(0, -17, 20, 10);
    gradient.addColorStop(0, light);
    gradient.addColorStop(0.52, warm);
    gradient.addColorStop(1, dark);
    ctx.fillStyle = gradient;
    ctx.fill();
    ctx.shadowBlur = 0;
    ctx.strokeStyle = dark;
    ctx.lineWidth = 1.2;
    ctx.stroke();
    ctx.beginPath();
    ctx.moveTo(1, 1);
    ctx.quadraticCurveTo(8, -8, 17, -15);
    ctx.moveTo(1, 1);
    ctx.quadraticCurveTo(10, 1, 16, 5);
    ctx.moveTo(1, 1);
    ctx.quadraticCurveTo(8, 6, 11, 10);
    ctx.strokeStyle = "rgba(38, 31, 27, .58)";
    ctx.lineWidth = 0.65;
    ctx.stroke();
    ctx.fillStyle = "rgba(255, 246, 218, .86)";
    for (let spot = 0; spot < 3; spot++) {
      ctx.beginPath();
      ctx.arc(14 + (spot % 2) * 3, -12 + spot * 2.1, 0.75, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.restore();
  }
  ctx.shadowBlur = 0;
  ctx.strokeStyle = dark;
  ctx.lineWidth = 1.35;
  ctx.beginPath();
  ctx.moveTo(0, -3);
  ctx.quadraticCurveTo(0, 2, 0, 5);
  ctx.moveTo(-0.5, -2);
  ctx.quadraticCurveTo(-4, -8, -6, -8);
  ctx.moveTo(0.5, -2);
  ctx.quadraticCurveTo(4, -8, 6, -8);
  ctx.stroke();
  ctx.restore();
}
