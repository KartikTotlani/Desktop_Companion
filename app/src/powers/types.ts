// Track B: Desktop Experience & Powers type definitions.
// Pure data definitions: no React, DOM, canvas or Tauri imports.
// Uses only erasable TypeScript syntax compatible with Node's type stripping.

export const POWER_TYPES = ["rain", "lightning", "fire", "snow", "web", "mask"] as const;
export type PowerType = (typeof POWER_TYPES)[number];

export const MASK_STYLES = ["web", "frost", "fire", "amber"] as const;
export type MaskStyle = (typeof MASK_STYLES)[number];

export interface MaskBounds {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface VisualMask {
  id: string;
  label: string;
  bounds: MaskBounds;
  style: MaskStyle;
  active: boolean;
  createdAt: number;
}

export interface LauncherTarget {
  path: string;
  label: string;
  enabled: boolean;
}

export interface LauncherState {
  target: LauncherTarget;
  launching: boolean;
  lastLaunchAt: number | null;
  launchCount: number;
  lastError: string | null;
}

export interface WeatherSettings {
  rainEnabled: boolean;
  rainIntensity: number; // 0.0 - 1.0
  lightningEnabled: boolean;
  lightningFrequencyMs: number;
  snowEnabled: boolean;
  snowIntensity: number;
}

export interface RainDropState {
  x: number;
  y: number;
  speed: number;
  length: number;
  alpha: number;
}

export interface SplashState {
  x: number;
  y: number;
  radius: number;
  maxRadius: number;
  alpha: number;
}

export interface LightningSegment {
  x1: number;
  y1: number;
  x2: number;
  y2: number;
  width: number;
}

export interface LightningStrike {
  id: string;
  segments: LightningSegment[];
  startTime: number;
  durationMs: number;
  active: boolean;
}

export interface WeatherSimulationState {
  settings: WeatherSettings;
  drops: RainDropState[];
  splashes: SplashState[];
  activeStrikes: LightningStrike[];
  lastStrikeAt: number;
}
