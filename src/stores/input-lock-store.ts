import { defineStore } from 'pinia';
import { InputLockService } from '@/lib/services/input-lock-service';
import type {
  InputLockSettings,
  InputLockShortcut,
  InputLockState,
  ShortcutCheck,
  UnlockWordCheck,
} from '@/lib/models/input-lock';
import { useAppStore } from './app-store';

let unlisten: (() => void) | null = null;
let watchStarting = false;
/** False once the page left while the listener was still being attached. */
let watchWanted = false;

export const useInputLockStore = defineStore('inputLock', {
  state: () => ({
    status: null as InputLockState | null,
    /** A settings write or a lock / unlock request is in flight. */
    working: false,
  }),
  getters: {
    locked(state): boolean {
      return state.status?.locked ?? false;
    },
  },
  actions: {
    /** Listen before reading, so a change between the two is not missed (idempotent). */
    async startWatch() {
      watchWanted = true;
      if (!unlisten && !watchStarting) {
        watchStarting = true;
        try {
          unlisten = await InputLockService.watchChanges((locked) => {
            if (this.status) this.status.locked = locked;
          });
        } catch {
          // The page still works; it refreshes after each of its own requests.
        } finally {
          watchStarting = false;
        }
        if (!watchWanted) this.stopWatch();
      }
      await this.load();
    },
    stopWatch() {
      watchWanted = false;
      unlisten?.();
      unlisten = null;
    },
    async load() {
      try {
        this.status = await InputLockService.getState();
      } catch (error) {
        useAppStore().reportError(error);
      }
    },
    async saveSettings(patch: Partial<InputLockSettings>) {
      if (!this.status || this.working) return;
      this.working = true;
      try {
        this.status = await InputLockService.setSettings({ ...this.status.settings, ...patch });
      } catch (error) {
        useAppStore().reportError(error);
      } finally {
        this.working = false;
      }
    },
    checkShortcut(shortcut: InputLockShortcut): Promise<ShortcutCheck> {
      return InputLockService.checkShortcut(shortcut);
    },
    checkUnlockWord(word: string): Promise<UnlockWordCheck> {
      return InputLockService.checkUnlockWord(word);
    },
    async lock() {
      if (this.working) return;
      this.working = true;
      try {
        this.status = await InputLockService.lock();
      } catch (error) {
        useAppStore().reportError(error);
      } finally {
        this.working = false;
      }
    },
    async unlock() {
      if (this.working) return;
      this.working = true;
      try {
        this.status = await InputLockService.unlock();
      } catch (error) {
        useAppStore().reportError(error);
      } finally {
        this.working = false;
      }
    },
  },
});
