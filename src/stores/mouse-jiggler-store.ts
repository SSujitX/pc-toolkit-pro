import { defineStore } from 'pinia';
import { MouseJigglerService } from '@/lib/services/mouse-jiggler-service';
import type { MouseJigglerSettings, MouseJigglerState } from '@/lib/models/mouse-jiggler';
import { useAppStore } from './app-store';

let unlisten: (() => void) | null = null;
let watchStarting = false;
/** False once the page left while the listener was still being attached. */
let watchWanted = false;

export const useMouseJigglerStore = defineStore('mouseJiggler', {
  state: () => ({
    state: null as MouseJigglerState | null,
    /** A settings write or a start / stop request is in flight. */
    working: false,
  }),
  getters: {
    running(store): boolean {
      return store.state?.status.running ?? false;
    },
  },
  actions: {
    /** Listen before reading, so a change between the two is not missed (idempotent). */
    async startWatch() {
      watchWanted = true;
      if (!unlisten && !watchStarting) {
        watchStarting = true;
        try {
          unlisten = await MouseJigglerService.watchStatus((status) => {
            if (this.state) this.state.status = status;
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
        this.state = await MouseJigglerService.getState();
      } catch (error) {
        useAppStore().reportError(error);
      }
    },
    /** Saved at once; a running jiggler picks the change up immediately. */
    async saveSettings(patch: Partial<MouseJigglerSettings>) {
      if (!this.state) return;
      // Applied locally first so quick successive edits build on each other.
      this.state.settings = { ...this.state.settings, ...patch };
      this.working = true;
      try {
        this.state = await MouseJigglerService.setSettings(this.state.settings);
      } catch (error) {
        useAppStore().reportError(error);
        // Show what is really stored again.
        void this.load();
      } finally {
        this.working = false;
      }
    },
    async start() {
      if (this.working) return;
      this.working = true;
      try {
        this.state = await MouseJigglerService.start();
      } catch (error) {
        useAppStore().reportError(error);
      } finally {
        this.working = false;
      }
    },
    async stop() {
      if (this.working) return;
      this.working = true;
      try {
        this.state = await MouseJigglerService.stop();
      } catch (error) {
        useAppStore().reportError(error);
      } finally {
        this.working = false;
      }
    },
  },
});
