import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  MOUSE_JIGGLER_CHANGED_EVENT,
  type JigglerStatus,
  type MouseJigglerSettings,
  type MouseJigglerState,
} from '@/lib/models/mouse-jiggler';

export class MouseJigglerService {
  static getState(): Promise<MouseJigglerState> {
    return invoke('get_mouse_jiggler_state');
  }

  static setSettings(settings: MouseJigglerSettings): Promise<MouseJigglerState> {
    return invoke('set_mouse_jiggler_settings', { settings });
  }

  static start(): Promise<MouseJigglerState> {
    return invoke('start_mouse_jiggler');
  }

  static stop(): Promise<MouseJigglerState> {
    return invoke('stop_mouse_jiggler');
  }

  /** Every status change of the run loop (phase, counters, issues, stop). */
  static watchStatus(handler: (status: JigglerStatus) => void): Promise<() => void> {
    return listen<JigglerStatus>(MOUSE_JIGGLER_CHANGED_EVENT, (event) => handler(event.payload));
  }
}
