export const APP_UPDATE_STATUS_IDS = {
  idle: 'idle',
  checking: 'checking',
  upToDate: 'upToDate',
  available: 'available',
  downloading: 'downloading',
  downloaded: 'downloaded',
  installing: 'installing',
  restartRequired: 'restartRequired',
  restarting: 'restarting',
  error: 'error',
} as const;

export type AppUpdateStatus = (typeof APP_UPDATE_STATUS_IDS)[keyof typeof APP_UPDATE_STATUS_IDS];

export const APP_UPDATE_FAILURE_STAGE_IDS = {
  download: 'download',
  install: 'install',
  restart: 'restart',
} as const;

export type AppUpdateFailureStage =
  (typeof APP_UPDATE_FAILURE_STAGE_IDS)[keyof typeof APP_UPDATE_FAILURE_STAGE_IDS];

export interface AppUpdateInfo {
  currentVersion: string;
  version: string;
  date?: string;
  notes: string;
}

export interface AppUpdateDownloadProgress {
  downloadedBytes: number;
  totalBytes: number | null;
  finished: boolean;
}

/** Mirrors Rust `commands::updates::AppUpdateNotice` (event `app-update-available`). */
export interface AppUpdateNotice {
  revision: number;
  /** Newer signed version found by the background check; null when there is nothing to announce. */
  version: string | null;
}

/** Mirrors Rust `pctoolkit_core::app_update::UpdatePreferences`. */
export interface AppUpdatePreferences {
  autoCheck: boolean;
  skippedVersion: string | null;
}

export const APP_UPDATE_AVAILABLE_EVENT = 'app-update-available';

/** Statuses in which a newer version is known and the shell should advertise it. */
export const APP_UPDATE_PENDING_STATUSES: readonly AppUpdateStatus[] = [
  APP_UPDATE_STATUS_IDS.available,
  APP_UPDATE_STATUS_IDS.downloading,
  APP_UPDATE_STATUS_IDS.downloaded,
  APP_UPDATE_STATUS_IDS.installing,
  APP_UPDATE_STATUS_IDS.restartRequired,
  APP_UPDATE_STATUS_IDS.restarting,
];

/** `v3.1.0` and `3.1.0` name the same release (matches the Rust normalization). */
export function sameVersion(a: string | null | undefined, b: string | null | undefined): boolean {
  if (!a || !b) return false;
  const normalize = (v: string) => v.trim().replace(/^v/i, '');
  return normalize(a) === normalize(b);
}

export const APP_UPDATE_CHECK_TIMEOUT_MS = 15_000;
export const APP_UPDATE_DOWNLOAD_TIMEOUT_MS = 5 * 60_000;
