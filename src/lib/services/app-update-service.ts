import { getVersion } from '@tauri-apps/api/app';
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { DownloadEvent, Update } from '@tauri-apps/plugin-updater';

import {
  APP_UPDATE_AVAILABLE_EVENT,
  APP_UPDATE_CHECK_TIMEOUT_MS,
  APP_UPDATE_DOWNLOAD_TIMEOUT_MS,
  type AppUpdateDownloadProgress,
  type AppUpdateInfo,
  type AppUpdateNotice,
  type AppUpdatePreferences,
} from '@/lib/models/app-update';

export class AppUpdateService {
  private static pendingUpdate: Update | null = null;
  private static checkPromise: Promise<AppUpdateInfo | null> | null = null;
  private static downloaded = false;

  static currentVersion(): Promise<string> {
    return getVersion();
  }

  static getPreferences(): Promise<AppUpdatePreferences> {
    return invoke('get_update_preferences');
  }

  static setPreferences(preferences: AppUpdatePreferences): Promise<AppUpdatePreferences> {
    return invoke('set_update_preferences', { preferences });
  }

  /**
   * Follow the Rust background check. Listens before reading the current notice (the first
   * check may finish before the page mounts) and drops stale revisions.
   */
  static async watchNotices(handler: (notice: AppUpdateNotice) => void): Promise<() => void> {
    let revision = -1;
    const accept = (notice: AppUpdateNotice) => {
      if (notice.revision <= revision) return;
      revision = notice.revision;
      handler(notice);
    };
    const unlisten = await listen<AppUpdateNotice>(APP_UPDATE_AVAILABLE_EVENT, (event) =>
      accept(event.payload)
    );
    try {
      accept(await invoke<AppUpdateNotice>('get_app_update_notice'));
    } catch {
      // The event still delivers later announcements.
    }
    return unlisten;
  }

  static check(): Promise<AppUpdateInfo | null> {
    if (AppUpdateService.checkPromise) return AppUpdateService.checkPromise;

    AppUpdateService.checkPromise = AppUpdateService.performCheck().finally(() => {
      AppUpdateService.checkPromise = null;
    });
    return AppUpdateService.checkPromise;
  }

  static async download(onProgress: (progress: AppUpdateDownloadProgress) => void): Promise<void> {
    const update = AppUpdateService.pendingUpdate;
    if (!update) throw new Error('No checked update is available for download.');
    if (AppUpdateService.downloaded) return;

    let downloadedBytes = 0;
    let totalBytes: number | null = null;
    const reportProgress = (event: DownloadEvent) => {
      if (event.event === 'Started') {
        totalBytes = event.data.contentLength ?? null;
      } else if (event.event === 'Progress') {
        downloadedBytes += event.data.chunkLength;
      }
      onProgress({
        downloadedBytes,
        totalBytes,
        finished: event.event === 'Finished',
      });
    };

    await update.download(reportProgress, {
      timeout: APP_UPDATE_DOWNLOAD_TIMEOUT_MS,
    });
    AppUpdateService.downloaded = true;
  }

  static async installDownloaded(): Promise<void> {
    const update = AppUpdateService.pendingUpdate;
    if (!update || !AppUpdateService.downloaded) {
      throw new Error('No downloaded update is available for installation.');
    }

    await update.install();
    AppUpdateService.pendingUpdate = null;
    AppUpdateService.downloaded = false;
  }

  static async restartApplication(): Promise<void> {
    const { relaunch } = await import('@tauri-apps/plugin-process');
    await relaunch();
  }

  static async dispose(): Promise<void> {
    const update = AppUpdateService.pendingUpdate;
    AppUpdateService.pendingUpdate = null;
    AppUpdateService.downloaded = false;
    if (update) await update.close();
  }

  private static async performCheck(): Promise<AppUpdateInfo | null> {
    await AppUpdateService.dispose();
    const { check } = await import('@tauri-apps/plugin-updater');
    const update = await check({
      timeout: APP_UPDATE_CHECK_TIMEOUT_MS,
    });
    if (!update) return null;

    AppUpdateService.pendingUpdate = update;
    return {
      currentVersion: update.currentVersion,
      version: update.version,
      date: update.date,
      notes: update.body?.trim() ?? '',
    };
  }
}
