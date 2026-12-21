/** Mirrors Rust `pctoolkit_core::mouse_jiggler` and `commands::mouse_jiggler`. */

export type JiggleStyle = 'natural' | 'subtle';
export type JiggleSpeed = 'slow' | 'normal' | 'fast';

export interface MouseJigglerSettings {
  style: JiggleStyle;
  intervalMinSecs: number;
  intervalMaxSecs: number;
  distanceMinPx: number;
  distanceMaxPx: number;
  speed: JiggleSpeed;
  returnToStart: boolean;
  scroll: boolean;
  scrollNotches: number;
  onlyWhenIdle: boolean;
  idleSecs: number;
  keepAwake: boolean;
  /** 0 = run until stopped. */
  stopAfterMinutes: number;
}

export type JigglerPhase = 'stopped' | 'waiting' | 'waitingForIdle' | 'moving';
export type JigglerIssue = 'blocked';
export type JigglerStopReason = 'user' | 'timeLimit' | 'unavailable';

/** Times are Unix milliseconds. */
export interface JigglerStatus {
  running: boolean;
  phase: JigglerPhase;
  startedAtMs: number | null;
  nextMoveAtMs: number | null;
  stopAtMs: number | null;
  moveCount: number;
  lastIssue: JigglerIssue | null;
  stopReason: JigglerStopReason | null;
}

/** Inclusive `[min, max]` ranges owned by Core. */
export interface JigglerLimits {
  intervalSecs: [number, number];
  distancePx: [number, number];
  idleSecs: [number, number];
  scrollNotches: [number, number];
  stopAfterMinutesMax: number;
}

export interface MouseJigglerState {
  settings: MouseJigglerSettings;
  status: JigglerStatus;
  limits: JigglerLimits;
  elevated: boolean;
}

export const MOUSE_JIGGLER_CHANGED_EVENT = 'mouse-jiggler-changed';

/** "Stop after" choices in minutes; 0 = never. */
export const STOP_AFTER_PRESETS = [0, 15, 30, 60, 120, 240, 480] as const;

/** Settings whose value is a whole number the user types. */
export type JigglerNumberKey =
  | 'intervalMinSecs'
  | 'intervalMaxSecs'
  | 'distanceMinPx'
  | 'distanceMaxPx'
  | 'scrollNotches'
  | 'idleSecs';
