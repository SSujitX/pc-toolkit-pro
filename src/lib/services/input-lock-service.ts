import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import {
  INPUT_LOCK_CHANGED_EVENT,
  type InputLockChanged,
  type InputLockSettings,
  type InputLockShortcut,
  type InputLockState,
  type ShortcutCheck,
  type UnlockWordCheck,
} from '@/lib/models/input-lock';

export class InputLockService {
  static getState(): Promise<InputLockState> {
    return invoke('get_input_lock_state');
  }

  static setSettings(settings: InputLockSettings): Promise<InputLockState> {
    return invoke('set_input_lock_settings', { settings });
  }

  static checkShortcut(shortcut: InputLockShortcut): Promise<ShortcutCheck> {
    return invoke('check_input_lock_shortcut', { shortcut });
  }

  static checkUnlockWord(word: string): Promise<UnlockWordCheck> {
    return invoke('check_input_lock_unlock_word', { word });
  }

  static lock(): Promise<InputLockState> {
    return invoke('lock_input');
  }

  static unlock(): Promise<InputLockState> {
    return invoke('unlock_input');
  }

  /** Lock changes from any source: this page, the global shortcut, or the unlock shortcut. */
  static watchChanges(handler: (locked: boolean) => void): Promise<() => void> {
    return listen<InputLockChanged>(INPUT_LOCK_CHANGED_EVENT, (event) =>
      handler(event.payload.locked)
    );
  }
}
