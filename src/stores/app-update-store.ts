import { defineStore } from 'pinia';

import {
  APP_UPDATE_FAILURE_STAGE_IDS,
  APP_UPDATE_PENDING_STATUSES,
  APP_UPDATE_STATUS_IDS,
  sameVersion,
  type AppUpdateFailureStage,
  type AppUpdateInfo,
  type AppUpdatePreferences,
  type AppUpdateStatus,
} from '@/lib/models/app-update';
import { AppUpdateService } from '@/lib/services/app-update-service';

/** Last version whose announcement the user has looked at (per-viewer convenience only). */
const SEEN_VERSION_KEY = 'pt-update-seen-version';

function normalizeError(error: unknown): string {
  if (error instanceof Error) return error.message.trim();
  return String(error ?? '').trim();
}

function readSeenVersion(): string {
  try {
    return localStorage.getItem(SEEN_VERSION_KEY) ?? '';
  } catch {
    return '';
  }
}

function writeSeenVersion(version: string) {
  try {
    localStorage.setItem(SEEN_VERSION_KEY, version);
  } catch {
    // Without storage the dot simply reappears next launch.
  }
}

let stopWatch: (() => void) | null = null;
let watchStarting = false;

interface AppUpdateState {
  status: AppUpdateStatus;
  currentVersion: string;
  update: AppUpdateInfo | null;
  checkError: string;
  downloadedBytes: number;
  totalBytes: number | null;
  actionError: string;
  failureStage: AppUpdateFailureStage | null;
  /** About / update dialog, hosted by the shell so the titlebar, sidebar and tray can open it. */
  dialogOpen: boolean;
  seenVersion: string;
  preferences: AppUpdatePreferences | null;
  preferencesSaving: boolean;
}

export const useAppUpdateStore = defineStore('app-update', {
  state: (): AppUpdateState => ({
    status: APP_UPDATE_STATUS_IDS.idle,
    currentVersion: '',
    update: null,
    checkError: '',
    downloadedBytes: 0,
    totalBytes: null,
    actionError: '',
    failureStage: null,
    dialogOpen: false,
    seenVersion: readSeenVersion(),
    preferences: null,
    preferencesSaving: false,
  }),
  getters: {
    busy: (state) =>
      state.status === APP_UPDATE_STATUS_IDS.checking ||
      state.status === APP_UPDATE_STATUS_IDS.downloading ||
      state.status === APP_UPDATE_STATUS_IDS.installing ||
      state.status === APP_UPDATE_STATUS_IDS.restarting,
    /** Newer version the shell should advertise (titlebar chip, tray item), if any. */
    pendingVersion: (state): string | null =>
      state.update && APP_UPDATE_PENDING_STATUSES.includes(state.status)
        ? state.update.version
        : null,
    /** Unread announcement: a pending version the user has not opened the dialog for yet. */
    noticeUnread(): boolean {
      const version = this.pendingVersion;
      return !!version && !this.dialogOpen && !sameVersion(version, this.seenVersion);
    },
    /** Dialog cannot be dismissed while a step that must finish is running. */
    dialogLocked: (state) =>
      state.status === APP_UPDATE_STATUS_IDS.checking ||
      state.status === APP_UPDATE_STATUS_IDS.installing ||
      state.status === APP_UPDATE_STATUS_IDS.restarting,
    downloadPercent: (state): number | null => {
      const total = state.totalBytes;
      if (!total || total <= 0) return null;
      return Math.min(100, Math.max(0, (state.downloadedBytes / total) * 100));
    },
  },
  actions: {
    async initialize() {
      if (this.currentVersion) return;
      try {
        this.currentVersion = await AppUpdateService.currentVersion();
      } catch {
        // Version falls back to package constant in the About UI.
      }
    },
    /**
     * Follow the Rust background check (idempotent). When it announces a version, a silent
     * frontend check acquires the updater handle so Download works without another click.
     */
    async startBackgroundWatch() {
      if (stopWatch || watchStarting) return;
      watchStarting = true;
      try {
        await this.loadPreferences();
        stopWatch = await AppUpdateService.watchNotices((notice) => {
          if (!notice.version || this.pendingVersion) return;
          void this.check(false);
        });
      } catch {
        // Manual checks from About keep working without the background watch.
      } finally {
        watchStarting = false;
      }
    },
    stopBackgroundWatch() {
      stopWatch?.();
      stopWatch = null;
    },
    async loadPreferences() {
      try {
        this.preferences = await AppUpdateService.getPreferences();
      } catch {
        this.preferences = null;
      }
    },
    async savePreferences(patch: Partial<AppUpdatePreferences>) {
      if (this.preferencesSaving) return;
      const base: AppUpdatePreferences = this.preferences ?? { autoCheck: true, skippedVersion: null };
      this.preferencesSaving = true;
      try {
        this.preferences = await AppUpdateService.setPreferences({ ...base, ...patch });
      } finally {
        this.preferencesSaving = false;
      }
    },
    /**
     * `manual` checks show every state (checking, up to date, errors) and ignore a skipped
     * version. Silent checks change nothing visible unless they find an unskipped update.
     */
    async check(manual = true) {
      if (
        this.status === APP_UPDATE_STATUS_IDS.downloaded ||
        this.status === APP_UPDATE_STATUS_IDS.restartRequired
      ) {
        return;
      }
      if (this.busy) return;
      // A silent check would replace the updater handle the dialog may be about to download.
      if (!manual && this.pendingVersion) return;

      const previousStatus = this.status;
      if (manual) {
        this.status = APP_UPDATE_STATUS_IDS.checking;
        this.checkError = '';
        this.actionError = '';
        this.failureStage = null;
      }

      try {
        await this.initialize();
        const update = await AppUpdateService.check();
        if (!update || (!manual && sameVersion(update.version, this.preferences?.skippedVersion))) {
          this.update = null;
          this.status = manual ? APP_UPDATE_STATUS_IDS.upToDate : previousStatus;
          return;
        }

        this.currentVersion = update.currentVersion;
        this.update = update;
        this.status = APP_UPDATE_STATUS_IDS.available;
        if (this.dialogOpen) this.markSeen();
      } catch (error) {
        if (manual) {
          this.status = APP_UPDATE_STATUS_IDS.error;
          this.checkError = normalizeError(error);
        } else {
          this.status = previousStatus;
        }
      }
    },
    async download() {
      if (!this.update || this.status !== APP_UPDATE_STATUS_IDS.available) return;

      this.status = APP_UPDATE_STATUS_IDS.downloading;
      this.downloadedBytes = 0;
      this.totalBytes = null;
      this.actionError = '';
      this.failureStage = null;

      try {
        await AppUpdateService.download((progress) => {
          this.downloadedBytes = progress.downloadedBytes;
          this.totalBytes = progress.totalBytes;
        });
        this.status = APP_UPDATE_STATUS_IDS.downloaded;
      } catch (error) {
        this.status = APP_UPDATE_STATUS_IDS.available;
        this.actionError = normalizeError(error);
        this.failureStage = APP_UPDATE_FAILURE_STAGE_IDS.download;
      }
    },
    async installDownloaded() {
      if (!this.update || this.status !== APP_UPDATE_STATUS_IDS.downloaded) return;

      this.status = APP_UPDATE_STATUS_IDS.installing;
      this.actionError = '';
      this.failureStage = null;

      try {
        await AppUpdateService.installDownloaded();
      } catch (error) {
        this.status = APP_UPDATE_STATUS_IDS.downloaded;
        this.actionError = normalizeError(error);
        this.failureStage = APP_UPDATE_FAILURE_STAGE_IDS.install;
        return;
      }

      this.status = APP_UPDATE_STATUS_IDS.restartRequired;
      await this.restartApplication();
    },
    async restartApplication() {
      if (!this.update || this.status !== APP_UPDATE_STATUS_IDS.restartRequired) return;

      this.status = APP_UPDATE_STATUS_IDS.restarting;
      this.actionError = '';
      this.failureStage = null;

      try {
        await AppUpdateService.restartApplication();
      } catch (error) {
        this.status = APP_UPDATE_STATUS_IDS.restartRequired;
        this.actionError = normalizeError(error);
        this.failureStage = APP_UPDATE_FAILURE_STAGE_IDS.restart;
      }
    },
    /** Stop announcing this version (a newer release is still announced). */
    async skipVersion() {
      const version = this.update?.version;
      if (!version || this.status !== APP_UPDATE_STATUS_IDS.available) return;
      await this.savePreferences({ skippedVersion: version });
      await AppUpdateService.dispose();
      this.update = null;
      this.status = APP_UPDATE_STATUS_IDS.idle;
      this.actionError = '';
      this.failureStage = null;
      this.dialogOpen = false;
    },
    markSeen() {
      const version = this.pendingVersion;
      if (!version || sameVersion(version, this.seenVersion)) return;
      this.seenVersion = version;
      writeSeenVersion(version);
    },
    openDialog() {
      this.dialogOpen = true;
      this.markSeen();
      void this.initialize();
    },
    closeDialog() {
      if (this.dialogLocked) return;
      this.markSeen();
      this.dialogOpen = false;
      this.resetIdle();
    },
    resetIdle() {
      if (this.busy) return;
      if (
        this.status === APP_UPDATE_STATUS_IDS.upToDate ||
        this.status === APP_UPDATE_STATUS_IDS.error
      ) {
        this.status = APP_UPDATE_STATUS_IDS.idle;
        this.checkError = '';
      }
      this.actionError = '';
      this.failureStage = null;
    },
  },
});
