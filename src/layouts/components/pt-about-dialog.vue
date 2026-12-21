<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { Check, ExternalLink, Info, RefreshCw, X } from '@lucide/vue';
import { openUrl } from '@tauri-apps/plugin-opener';
import { APP_NAME, APP_VERSION } from '@/lib/models/application-shell';
import {
  APP_UPDATE_FAILURE_STAGE_IDS,
  APP_UPDATE_STATUS_IDS,
} from '@/lib/models/app-update';
import { trapDialogFocus } from '@/lib/services/dialog-focus-service';
import { formatBytes } from '@/lib/utils/format';
import { useAppStore } from '@/stores/app-store';
import { useAppUpdateStore } from '@/stores/app-update-store';
import appLogo from '@/assets/brand/logo.png';

const GITHUB_URL = 'https://github.com/SSujitX/pc-toolkit-pro';
const LICENSE_URL = 'https://github.com/SSujitX/pc-toolkit-pro/blob/master/LICENSE';
const DEVELOPER_URL = 'https://github.com/SSujitX';
const COPYRIGHT_YEAR = 2025;

const { t } = useI18n();
const app = useAppStore();
const updates = useAppUpdateStore();

const panel = ref<HTMLElement | null>(null);
let releaseFocus: (() => void) | null = null;
watch(
  panel,
  (el) => {
    releaseFocus?.();
    releaseFocus = el ? trapDialogFocus(el, () => updates.closeDialog()) : null;
  },
  { flush: 'post' }
);
onBeforeUnmount(() => releaseFocus?.());

const displayVersion = computed(() => updates.currentVersion || APP_VERSION);

const checking = computed(() => updates.status === APP_UPDATE_STATUS_IDS.checking);
const upToDate = computed(() => updates.status === APP_UPDATE_STATUS_IDS.upToDate);
const available = computed(() => updates.status === APP_UPDATE_STATUS_IDS.available);
const downloading = computed(() => updates.status === APP_UPDATE_STATUS_IDS.downloading);
const downloaded = computed(() => updates.status === APP_UPDATE_STATUS_IDS.downloaded);
const installing = computed(() => updates.status === APP_UPDATE_STATUS_IDS.installing);
const restartRequired = computed(
  () => updates.status === APP_UPDATE_STATUS_IDS.restartRequired,
);
const restarting = computed(() => updates.status === APP_UPDATE_STATUS_IDS.restarting);
const checkFailed = computed(() => updates.status === APP_UPDATE_STATUS_IDS.error);
const updateFocused = computed(() => !!updates.pendingVersion);

const statusTitle = computed(() => {
  if (checking.value) return t('settings.updateChecking');
  if (upToDate.value) return t('settings.upToDate');
  if (available.value) return t('settings.updateAvailable');
  if (downloading.value) return t('settings.updateDownloading');
  if (downloaded.value) return t('settings.updateDownloaded');
  if (installing.value) return t('settings.updateInstalling');
  if (restartRequired.value) return t('settings.updateRestartRequired');
  if (restarting.value) return t('settings.updateRestarting');
  if (checkFailed.value) return t('settings.updateCheckFailed');
  return t('settings.softwareUpdate');
});

const statusBody = computed(() => {
  const version = updates.update?.version ?? displayVersion.value;
  if (checking.value) return t('settings.updateCheckingBody');
  if (upToDate.value) {
    return t('settings.upToDateBody', { name: APP_NAME, version: displayVersion.value });
  }
  if (available.value) return t('settings.updateAvailableBody', { version });
  if (downloading.value) {
    if (updates.totalBytes) {
      return t('settings.updateDownloadProgress', {
        downloaded: formatBytes(updates.downloadedBytes),
        total: formatBytes(updates.totalBytes),
      });
    }
    return t('settings.updateDownloading');
  }
  if (downloaded.value) return t('settings.updateDownloadedBody', { version });
  if (installing.value) return t('settings.updateInstallingBody');
  if (restartRequired.value) return t('settings.updateRestartRequiredBody', { version });
  if (restarting.value) return t('settings.updateRestarting');
  if (checkFailed.value) {
    return updates.checkError || t('settings.updateCheckFailed');
  }
  return t('settings.softwareUpdateBody');
});

const actionErrorTitle = computed(() => {
  if (updates.failureStage === APP_UPDATE_FAILURE_STAGE_IDS.install) {
    return t('settings.installFailed');
  }
  if (updates.failureStage === APP_UPDATE_FAILURE_STAGE_IDS.restart) {
    return t('settings.restartFailed');
  }
  return t('settings.downloadFailed');
});

const primaryLabel = computed(() => {
  if (checking.value) return t('settings.updateChecking');
  if (available.value) {
    return updates.failureStage ? t('settings.updateRetry') : t('settings.downloadUpdate');
  }
  if (downloaded.value) return t('settings.installAndRestart');
  if (installing.value) return t('settings.updateInstalling');
  if (restartRequired.value) return t('settings.restartNow');
  if (restarting.value) return t('settings.updateRestarting');
  if (checkFailed.value) return t('settings.updateRetry');
  return t('settings.checkUpdates');
});

const dismissLabel = computed(() => {
  if (available.value) return t('settings.notNow');
  if (downloaded.value || restartRequired.value) return t('settings.later');
  return t('common.close');
});

async function openExternal(url: string) {
  try {
    await openUrl(url);
  } catch (error) {
    app.reportError(error);
  }
}

async function onPrimaryAction() {
  if (available.value) {
    await updates.download();
    return;
  }
  if (downloaded.value) {
    await updates.installDownloaded();
    return;
  }
  if (restartRequired.value) {
    await updates.restartApplication();
    return;
  }
  await updates.check(true);
}

async function onSkipVersion() {
  try {
    await updates.skipVersion();
  } catch (error) {
    app.reportError(error);
  }
}
</script>

<template>
  <div class="about-root" role="dialog" aria-modal="true" :aria-label="t('settings.aboutTitle')">
    <div class="about-overlay" @click="updates.closeDialog()" />
    <div ref="panel" class="about-panel">
      <button
        type="button"
        class="about-close"
        :aria-label="t('common.close')"
        :disabled="updates.dialogLocked"
        @click="updates.closeDialog()"
      >
        <X :size="16" :stroke-width="2" />
      </button>

      <template v-if="!updateFocused">
        <img :src="appLogo" :alt="APP_NAME" class="about-logo" width="72" height="72" />
        <h2>{{ t('settings.aboutTitle') }}</h2>
        <p class="about-version">{{ displayVersion }}</p>
        <p class="about-desc">{{ t('settings.aboutDialogBody') }}</p>

        <div class="about-links">
          <button type="button" class="link" @click="openExternal(GITHUB_URL)">
            {{ t('settings.github') }}
            <ExternalLink :size="13" :stroke-width="2" />
          </button>
          <button type="button" class="link" @click="openExternal(LICENSE_URL)">
            {{ t('settings.license') }}
            <ExternalLink :size="13" :stroke-width="2" />
          </button>
        </div>
      </template>

      <template v-else>
        <img :src="appLogo" :alt="APP_NAME" class="about-logo compact" width="52" height="52" />
        <h2>{{ t('settings.updateAvailable') }} {{ updates.update?.version }}</h2>
        <p class="about-version">
          {{ t('settings.versionShort', { version: displayVersion }) }}
        </p>
        <div v-if="updates.update?.notes" class="release-notes">
          <strong>{{ t('settings.releaseNotes') }}</strong>
          <p>{{ updates.update.notes }}</p>
        </div>
        <p v-else class="about-desc">{{ t('settings.noReleaseNotes') }}</p>
      </template>

      <div class="status-card" aria-live="polite">
        <span class="status-icon" aria-hidden="true">
          <RefreshCw
            v-if="checking || downloading || installing || restarting"
            class="spin"
            :size="18"
            :stroke-width="1.9"
          />
          <Check v-else-if="upToDate || downloaded || restartRequired" :size="18" :stroke-width="1.9" />
          <Info v-else :size="18" :stroke-width="1.9" />
        </span>
        <div>
          <strong>{{ statusTitle }}</strong>
          <p>{{ statusBody }}</p>
        </div>
      </div>

      <div v-if="downloading" class="download-track-wrap">
        <div
          class="download-track"
          role="progressbar"
          :aria-valuenow="
            updates.downloadPercent === null ? undefined : Math.round(updates.downloadPercent)
          "
          aria-valuemin="0"
          aria-valuemax="100"
        >
          <span
            :class="{ indeterminate: updates.downloadPercent === null }"
            :style="
              updates.downloadPercent === null ? undefined : { width: `${updates.downloadPercent}%` }
            "
          />
        </div>
      </div>

      <div v-if="updates.actionError" class="action-error" role="alert">
        <strong>{{ actionErrorTitle }}</strong>
        <p>{{ updates.actionError }}</p>
      </div>

      <div class="about-actions">
        <button
          v-if="!downloading && !installing && !restarting"
          type="button"
          class="pt-btn"
          :disabled="updates.dialogLocked"
          @click="updates.closeDialog()"
        >
          {{ dismissLabel }}
        </button>
        <button v-if="downloading" type="button" class="pt-btn" @click="updates.closeDialog()">
          {{ t('settings.continueInBackground') }}
        </button>
        <button
          v-if="!downloading"
          type="button"
          class="pt-btn pt-btn-primary"
          data-autofocus
          :disabled="checking || installing || restarting"
          @click="onPrimaryAction"
        >
          <RefreshCw
            v-if="checking || installing || restarting"
            class="spin"
            :size="15"
            :stroke-width="2"
          />
          {{ primaryLabel }}
        </button>
      </div>

      <button
        v-if="available"
        type="button"
        class="skip-link"
        :disabled="updates.preferencesSaving"
        @click="onSkipVersion"
      >
        {{ t('settings.skipVersion', { version: updates.update?.version ?? '' }) }}
      </button>

      <footer class="about-credit">
        <span>{{ t('settings.developedBy') }} SSujitX</span>
        <span class="sep" aria-hidden="true">|</span>
        <button type="button" class="credit-link" @click="openExternal(DEVELOPER_URL)">
          github.com/SSujitX
        </button>
        <span class="sep" aria-hidden="true">|</span>
        <span>© {{ COPYRIGHT_YEAR }}</span>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.about-root {
  position: fixed;
  inset: 0;
  z-index: 90;
  display: grid;
  place-items: center;
}
.about-overlay {
  position: absolute;
  inset: 0;
  background: rgb(0 0 0 / 28%);
}
.about-panel {
  position: relative;
  z-index: 1;
  width: min(440px, calc(100vw - 32px));
  max-height: calc(100vh - 48px);
  overflow: auto;
  padding: 28px 24px 16px;
  border: 1px solid color-mix(in oklab, var(--border) 75%, transparent);
  border-radius: 24px;
  background: var(--card);
  box-shadow: 0 28px 60px -28px color-mix(in oklab, var(--foreground) 40%, transparent);
  text-align: center;
  outline: none;
}
.about-close {
  position: absolute;
  top: 12px;
  right: 12px;
  display: grid;
  width: 32px;
  height: 32px;
  place-items: center;
  border: 0;
  border-radius: 10px;
  background: transparent;
  color: var(--muted-foreground);
  cursor: pointer;
}
.about-close:hover:not(:disabled) {
  background: color-mix(in oklab, var(--muted) 70%, transparent);
  color: var(--foreground);
}
.about-close:disabled {
  opacity: 0.4;
  cursor: default;
}
.about-logo {
  width: 72px;
  height: 72px;
  margin: 8px auto 0;
  border-radius: 18px;
  object-fit: cover;
  box-shadow: var(--shadow-card);
}
.about-logo.compact {
  width: 52px;
  height: 52px;
  border-radius: 14px;
}
.about-panel h2 {
  margin: 14px 0 0;
  font-size: 1.125rem;
  font-weight: 700;
  letter-spacing: -0.02em;
}
.about-version {
  margin: 4px 0 0;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
}
.about-desc {
  margin: 12px auto 0;
  max-width: 34ch;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
  line-height: 1.45;
}
.about-links {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  gap: 14px;
  margin-top: 14px;
}
.link {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  border: 0;
  background: transparent;
  color: var(--primary);
  font-size: 0.8125rem;
  font-weight: 650;
  cursor: pointer;
}
.link:hover {
  text-decoration: underline;
}
.release-notes {
  margin: 14px auto 0;
  max-width: 36ch;
  padding: 12px 14px;
  border-radius: 14px;
  background: color-mix(in oklab, var(--muted) 45%, transparent);
  text-align: left;
}
.release-notes strong {
  display: block;
  font-size: 0.75rem;
  font-weight: 650;
}
/* Release notes come from categorized commit lists and can be long; keep the actions visible. */
.release-notes p {
  max-height: 180px;
  margin: 6px 0 0;
  overflow: auto;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  line-height: 1.45;
  white-space: pre-wrap;
}
.status-card {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  margin-top: 18px;
  padding: 14px;
  border-radius: 16px;
  background: color-mix(in oklab, var(--muted) 55%, transparent);
  text-align: left;
}
.status-icon {
  display: grid;
  width: 34px;
  height: 34px;
  flex: none;
  place-items: center;
  border-radius: 10px;
  background: color-mix(in oklab, var(--primary) 12%, transparent);
  color: var(--primary);
}
.status-card strong {
  display: block;
  font-size: 0.8125rem;
}
.status-card p {
  margin: 3px 0 0;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  line-height: 1.4;
}
.download-track-wrap {
  margin-top: 12px;
}
.download-track {
  overflow: hidden;
  height: 6px;
  border-radius: 999px;
  background: color-mix(in oklab, var(--muted) 80%, transparent);
}
.download-track > span {
  display: block;
  height: 100%;
  border-radius: inherit;
  background: var(--primary);
  transition: width 120ms ease;
}
.download-track > span.indeterminate {
  width: 36%;
  animation: progress-slide 1.1s ease-in-out infinite;
}
.action-error {
  margin-top: 12px;
  padding: 10px 12px;
  border-radius: 12px;
  background: color-mix(in oklab, var(--destructive) 12%, transparent);
  text-align: left;
}
.action-error strong {
  display: block;
  font-size: 0.75rem;
}
.action-error p {
  margin: 4px 0 0;
  color: var(--muted-foreground);
  font-size: 0.72rem;
  line-height: 1.4;
}
.about-actions {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 10px;
  margin-top: 18px;
}
.about-actions .pt-btn {
  width: 100%;
}
.about-actions:has(> :only-child) {
  grid-template-columns: 1fr;
}
.skip-link {
  margin-top: 10px;
  border: 0;
  background: transparent;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  font-weight: 600;
  cursor: pointer;
}
.skip-link:hover:not(:disabled) {
  color: var(--foreground);
  text-decoration: underline;
}
.skip-link:disabled {
  opacity: 0.5;
  cursor: default;
}
.about-credit {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: center;
  gap: 6px;
  margin-top: 16px;
  padding-top: 12px;
  border-top: 1px solid color-mix(in oklab, var(--border) 70%, transparent);
  color: var(--muted-foreground);
  font-size: 0.6875rem;
  line-height: 1.4;
}
.about-credit .sep {
  opacity: 0.55;
}
.credit-link {
  border: 0;
  background: transparent;
  color: var(--primary);
  font: inherit;
  cursor: pointer;
}
.credit-link:hover {
  text-decoration: underline;
}
.spin {
  animation: spin 0.9s linear infinite;
}
@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}
@keyframes progress-slide {
  0% {
    transform: translateX(-120%);
  }
  100% {
    transform: translateX(320%);
  }
}
@media (prefers-reduced-motion: reduce) {
  .spin {
    animation: none;
  }
  /* Indeterminate download: a calm pulsing bar instead of a sliding one. */
  .download-track > span.indeterminate {
    width: 100%;
    animation: progress-pulse 1.6s ease-in-out infinite;
  }
}
@keyframes progress-pulse {
  50% {
    opacity: 0.45;
  }
}
@media (max-width: 720px) {
  .about-actions {
    grid-template-columns: 1fr;
  }
}
</style>
