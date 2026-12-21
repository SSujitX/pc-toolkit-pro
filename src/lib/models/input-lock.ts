/** Mirrors Rust `pctoolkit_core::input_lock` and `commands::input_lock`. */

/** `key` is a `KeyboardEvent.code` value: `KeyA`–`KeyZ`, `Digit0`–`Digit9`, `F1`–`F12`. */
export interface InputLockShortcut {
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  key: string;
}

export interface InputLockSettings {
  hotkeyEnabled: boolean;
  shortcut: InputLockShortcut;
  /** Lower-case letters and digits; empty = no unlock word. */
  unlockWord: string;
  /** Typing the word in any program locks as well; without a word it does nothing. */
  lockWithWord: boolean;
  blockKeyboard: boolean;
  blockMouseButtons: boolean;
  freezePointer: boolean;
}

export type LockTriggerState = 'off' | 'ready' | 'unavailable';

export type ShortcutCheck = 'ok' | 'unsupportedKey' | 'needsModifiers' | 'reserved';

export type UnlockWordCheck = 'ok' | 'tooShort' | 'tooLong' | 'unsupportedCharacter';

export interface InputLockState {
  settings: InputLockSettings;
  locked: boolean;
  /** Locking with the shortcut from any program. */
  hotkey: LockTriggerState;
  /** Locking by typing the word in any program. */
  word: LockTriggerState;
  available: boolean;
  elevated: boolean;
}

export interface InputLockChanged {
  locked: boolean;
}

export const INPUT_LOCK_CHANGED_EVENT = 'input-lock-changed';

const MODIFIER_CODES = new Set([
  'ControlLeft',
  'ControlRight',
  'AltLeft',
  'AltRight',
  'ShiftLeft',
  'ShiftRight',
  'MetaLeft',
  'MetaRight',
]);

/** True for a key that only modifies others (never the main key of a shortcut). */
export function isModifierCode(code: string): boolean {
  return MODIFIER_CODES.has(code);
}

/** Legend printed on the key: `KeyL` → `L`, `Digit1` → `1`, `F9` → `F9`. */
export function shortcutKeyLabel(code: string): string {
  if (code.startsWith('Key')) return code.slice(3);
  if (code.startsWith('Digit')) return code.slice(5);
  return code;
}

export function sameShortcut(a: InputLockShortcut, b: InputLockShortcut): boolean {
  return a.ctrl === b.ctrl && a.alt === b.alt && a.shift === b.shift && a.key === b.key;
}
