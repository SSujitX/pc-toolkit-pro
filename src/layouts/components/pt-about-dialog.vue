<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { openUrl } from '@tauri-apps/plugin-opener';
import { APP_NAME, APP_VERSION } from '@/lib/models/application-shell';
import {
  APP_UPDATE_FAILURE_STAGE_IDS,
  APP_UPDATE_STATUS_IDS,
} from '@/lib/models/app-update';
import { trapDialogFocus } from '@/lib/services/dialog-focus-service';
import { formatBytes } from '@/lib/utils/format';
import { parseReleaseNotes } from '@/lib/utils/release-notes';
import { useAppStore } from '@/stores/app-store';
import { useAppUpdateStore } from '@/stores/app-update-store';
import appLogo from '@/assets/brand/logo.png';

const GITHUB_URL = 'https://github.com/SSujitX/pc-toolkit-pro';
const LICENSE_URL = 'https://github.com/SSujitX/pc-toolkit-pro/blob/master/LICENSE';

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
const releaseNotes = computed(() => parseReleaseNotes(updates.update?.notes, APP_NAME));
const releaseUrl = computed(() => `${GITHUB_URL}/releases/tag/v${updates.pendingVersion}`);

const busy = computed(() => checking.value || installing.value || restarting.value);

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
  return '';
});

const statusBody = computed(() => {
  const version = updates.update?.version ?? displayVersion.value;
  if (downloading.value && updates.totalBytes) {
    return t('settings.updateDownloadProgress', {
      downloaded: formatBytes(updates.downloadedBytes),
      total: formatBytes(updates.totalBytes),
    });
  }
  if (downloaded.value) return t('settings.updateDownloadedBody', { version });
  if (installing.value) return t('settings.updateInstallingBody');
  if (restartRequired.value) return t('settings.updateRestartRequiredBody', { version });
  if (checkFailed.value) return updates.checkError || t('settings.updateCheckFailedBody');
  return '';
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
  return t('settings.checkForUpdates');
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
  <div class="pt-modal about" role="dialog" aria-modal="true" aria-labelledby="pt-about-title">
    <div class="pt-modal-overlay" @click="updates.closeDialog()" />
    <div ref="panel" class="pt-modal-panel">
      <header class="brand">
        <img :src="appLogo" alt="" width="52" height="52" />
        <div>
          <h2 id="pt-about-title">
            {{ updateFocused ? t('settings.updateTitle', { version: updates.pendingVersion }) : APP_NAME }}
          </h2>
          <p>
            {{
              updateFocused
                ? t('settings.installedVersion', { version: displayVersion })
                : t('settings.version', { version: displayVersion })
            }}
          </p>
        </div>
      </header>

      <div class="pt-modal-body">
        <template v-if="updateFocused">
          <div v-if="releaseNotes.length" class="release-notes">
            <template v-for="(block, index) in releaseNotes" :key="index">
              <h3 v-if="block.kind === 'heading'">{{ block.text }}</h3>
              <ul v-else-if="block.kind === 'list'">
                <li v-for="(item, itemIndex) in block.items" :key="itemIndex">{{ item }}</li>
              </ul>
              <p v-else>{{ block.text }}</p>
            </template>
          </div>
          <button type="button" class="pt-link" @click="openExternal(releaseUrl)">
            {{ t('settings.seeChanges') }}
          </button>
        </template>
        <template v-else>
          <p class="made-by">{{ t('settings.madeBy') }}</p>
          <p class="links">
            <button type="button" class="pt-link" @click="openExternal(GITHUB_URL)">
              {{ t('settings.github') }}
            </button>
            <button type="button" class="pt-link" @click="openExternal(LICENSE_URL)">
              {{ t('settings.license') }}
            </button>
          </p>
        </template>

        <div class="status" aria-live="polite">
          <template v-if="statusTitle && !(available && updateFocused)">
            <span v-if="busy" class="pt-spinner" aria-hidden="true" />
            <p>
              <strong>{{ statusTitle }}</strong>
              <template v-if="statusBody"> {{ statusBody }}</template>
            </p>
          </template>
        </div>

        <div
          v-if="downloading"
          class="pt-cells"
          data-busy="true"
          role="progressbar"
          :aria-label="t('settings.updateDownloading')"
          :aria-valuenow="updates.downloadPercent === null ? undefined : Math.round(updates.downloadPercent)"
          aria-valuemin="0"
          aria-valuemax="100"
        >
          <span v-if="updates.downloadPercent === null" class="sweep" />
          <span v-else class="fill" :style="{ '--value': updates.downloadPercent }" />
        </div>

        <p v-if="updates.actionError" class="pt-notice" data-tone="danger" role="alert">
          <span><strong>{{ actionErrorTitle }}</strong> {{ updates.actionError }}</span>
        </p>
      </div>

      <footer class="pt-modal-foot">
        <button
          v-if="available"
          type="button"
          class="pt-link skip"
          :disabled="updates.preferencesSaving"
          @click="onSkipVersion"
        >
          {{ t('settings.skipVersion', { version: updates.update?.version ?? '' }) }}
        </button>
        <button v-if="downloading" type="button" class="pt-btn" @click="updates.closeDialog()">
          {{ t('settings.continueInBackground') }}
        </button>
        <template v-else>
          <button
            v-if="!installing && !restarting"
            type="button"
            class="pt-btn"
            :disabled="updates.dialogLocked"
            @click="updates.closeDialog()"
          >
            {{ dismissLabel }}
          </button>
          <button
            type="button"
            class="pt-btn pt-btn-primary"
            data-autofocus
            :disabled="busy"
            @click="onPrimaryAction"
          >
            {{ primaryLabel }}
          </button>
        </template>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.about {
  --modal-width: 460px;
}
.brand {
  display: flex;
  align-items: center;
  gap: 16px;
  padding: 22px 20px 14px;
}
.brand img {
  flex: none;
  object-fit: contain;
}
.brand h2 {
  margin: 0;
  font-size: var(--text-heading);
  line-height: 1.2;
}
.brand p {
  margin: 2px 0 0;
  color: var(--muted-foreground);
  font-size: var(--text-body);
}
h3 {
  margin: 0 0 4px;
  font-size: var(--text-section);
}
.release-notes {
  max-height: 240px;
  margin-bottom: 12px;
  overflow: auto;
  color: var(--muted-foreground);
  line-height: 1.6;
  overflow-wrap: anywhere;
}
.release-notes h3 {
  color: var(--foreground);
}
.release-notes ul,
.release-notes p {
  margin: 0 0 12px;
}
.release-notes ul {
  padding-left: 18px;
  list-style: disc;
}
.made-by {
  margin: 0;
  color: var(--muted-foreground);
}
.links {
  display: flex;
  flex-wrap: wrap;
  gap: 4px 16px;
  margin: 4px 0 0;
}
.links .pt-link {
  font-size: var(--text-body);
}
.status {
  display: flex;
  min-height: 34px;
  align-items: center;
  gap: 10px;
  margin-top: 10px;
}
.status p {
  margin: 0;
  color: var(--muted-foreground);
  line-height: 1.5;
}
.status strong {
  color: var(--foreground);
  font-weight: 600;
}
.pt-notice {
  margin-top: 8px;
}
.skip {
  margin-right: auto;
  color: var(--muted-foreground);
}
</style>
