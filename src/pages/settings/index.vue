<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtSoftSelect from '@/components/custom/pt-soft-select.vue';
import PtSwitch from '@/components/custom/pt-switch.vue';
import type { AppStartupSettings, AppStartupStatus } from '@/lib/models/app-settings';
import { useMemoryCleanerStore } from '@/stores/memory-cleaner-store';
import { APP_VERSION } from '@/lib/models/application-shell';
import { SettingsApi } from '@/lib/services/api-services';
import { useAppStore, type ThemeMode } from '@/stores/app-store';
import { useAppUpdateStore } from '@/stores/app-update-store';
import { useHistoryStore } from '@/stores/history-store';
import {
  HISTORY_LIMIT_MAX,
  HISTORY_LIMIT_MIN,
  HISTORY_LIMIT_PRESETS,
} from '@/lib/models/history';

const { t } = useI18n();
const app = useAppStore();
const updates = useAppUpdateStore();
const history = useHistoryStore();

/* Startup & administrator: start with Windows, start in tray, always elevated. */
const startup = ref<AppStartupStatus | null>(null);
const startupSaving = ref(false);
const memory = useMemoryCleanerStore();

async function loadStartupSettings() {
  try {
    startup.value = await SettingsApi.getStartupSettings();
  } catch {
    startup.value = null;
  }
}

async function updateStartup(patch: Partial<AppStartupSettings>) {
  if (!startup.value || startupSaving.value) return;
  startupSaving.value = true;
  try {
    startup.value = await SettingsApi.setStartupSettings({ ...startup.value.settings, ...patch });
  } catch (error) {
    app.reportError(error);
  } finally {
    startupSaving.value = false;
  }
}

/** Run-as-admin is on but this copy is not elevated: offer the UAC restart now. */
const needsElevatedRestart = computed(
  () => !!startup.value && startup.value.settings.runAsAdmin && !startup.value.elevated
);
const startupNote = computed(() => {
  const s = startup.value;
  if (!s) return '';
  if (s.registration === 'failed') return t('settings.startup.noteFailed');
  if (s.registration === 'needsAdminToCreateTask') return t('settings.startup.noteNeedsAdminCreate');
  if (s.registration === 'needsAdminToRemoveTask') return t('settings.startup.noteNeedsAdminRemove');
  if (s.registration === 'elevatedTask') return t('settings.startup.noteElevatedTask');
  return '';
});

/* Activity history retention: presets plus a custom number (1–1000). */
const CUSTOM_LIMIT = 'custom';
const customMode = ref(false);
const customLimit = ref<number | null>(null);
const historyLimit = computed(() => history.settings?.maxRecords ?? 100);
const isPresetLimit = computed(() =>
  (HISTORY_LIMIT_PRESETS as readonly number[]).includes(historyLimit.value)
);
const historyLimitValue = computed<string | number>(() =>
  customMode.value || !isPresetLimit.value ? CUSTOM_LIMIT : historyLimit.value
);
const historyLimitOptions = computed(() => [
  ...HISTORY_LIMIT_PRESETS.map((value) => ({
    value,
    label: t('settings.historyLimitOption', { count: value }, value),
  })),
  { value: CUSTOM_LIMIT, label: t('settings.historyLimitCustom') },
]);
const historyCount = computed(() => history.records.length);

function onHistoryLimitChange(value: string | number) {
  if (value === CUSTOM_LIMIT) {
    customMode.value = true;
    customLimit.value = historyLimit.value;
    return;
  }
  customMode.value = false;
  void history.saveSettings({ maxRecords: Number(value) });
}

function commitCustomLimit() {
  const raw = Math.round(Number(customLimit.value));
  if (!Number.isFinite(raw) || customLimit.value === null) {
    customLimit.value = historyLimit.value;
    return;
  }
  const value = Math.min(HISTORY_LIMIT_MAX, Math.max(HISTORY_LIMIT_MIN, raw));
  customLimit.value = value;
  if (value !== historyLimit.value) void history.saveSettings({ maxRecords: value });
}

const themeOptions = computed<{ value: ThemeMode; label: string }[]>(() => [
  { value: 'system', label: t('settings.themeSystem') },
  { value: 'light', label: t('settings.light') },
  { value: 'dark', label: t('settings.dark') },
]);

const displayVersion = computed(() => updates.currentVersion || APP_VERSION);
const autoCheckUpdates = computed(() => updates.preferences?.autoCheck ?? true);

async function setAutoCheckUpdates(value: boolean) {
  try {
    await updates.savePreferences({ autoCheck: value });
  } catch (error) {
    app.reportError(error);
  }
}

async function openDataFolder() {
  try {
    await SettingsApi.openAppDataFolder();
  } catch (error) {
    app.reportError(error);
  }
}

onMounted(() => {
  void updates.initialize();
  void updates.loadPreferences();
  void history.loadSettings().then(() => {
    customLimit.value = historyLimit.value;
  });
  void history.load({ reportError: false });
  void loadStartupSettings();
});
</script>

<template>
  <PtPageShell :title="t('settings.title')" narrow>
    <section class="pt-sheet">
      <h2>{{ t('settings.groups.updates') }}</h2>
      <div class="pt-panel">
        <div class="pt-row">
          <div class="pt-row-copy">
            <strong>{{ t('settings.version', { version: displayVersion }) }}</strong>
            <small v-if="updates.pendingVersion">
              {{ t('settings.updateReady', { version: updates.pendingVersion }) }}
            </small>
            <small v-else-if="updates.preferences?.skippedVersion">
              {{ t('settings.skippedVersion', { version: updates.preferences.skippedVersion }) }}
              <button
                type="button"
                class="pt-link"
                :disabled="updates.preferencesSaving"
                @click="updates.savePreferences({ skippedVersion: null })"
              >
                {{ t('settings.unskipVersion') }}
              </button>
            </small>
          </div>
          <button
            type="button"
            class="pt-btn"
            :class="{ 'pt-btn-primary': updates.pendingVersion }"
            @click="updates.openDialog()"
          >
            {{ updates.pendingVersion ? t('settings.seeUpdate') : t('settings.checkForUpdates') }}
          </button>
        </div>
        <div class="pt-row">
          <div class="pt-row-copy">
            <strong>{{ t('settings.autoUpdate') }}</strong>
            <small>{{ t('settings.autoUpdateBody') }}</small>
          </div>
          <PtSwitch
            :model-value="autoCheckUpdates"
            :disabled="updates.preferencesSaving || !updates.preferences"
            :aria-label="t('settings.autoUpdate')"
            @update:model-value="setAutoCheckUpdates"
          />
        </div>
      </div>
    </section>

    <section class="pt-sheet">
      <h2>{{ t('settings.groups.appearance') }}</h2>
      <div class="pt-panel">
        <div class="pt-row">
          <div class="pt-row-copy">
            <strong>{{ t('settings.theme') }}</strong>
          </div>
          <div class="pt-segment" role="group" :aria-label="t('settings.theme')">
            <button
              v-for="option in themeOptions"
              :key="option.value"
              type="button"
              :data-active="app.theme === option.value"
              :aria-pressed="app.theme === option.value"
              @click="app.setTheme(option.value)"
            >
              {{ option.label }}
            </button>
          </div>
        </div>
      </div>
    </section>

    <section v-if="startup" class="pt-sheet">
      <h2>{{ t('settings.groups.startup') }}</h2>
      <div class="pt-panel">
        <div class="pt-row">
          <div class="pt-row-copy">
            <strong>{{ t('settings.startup.withWindows') }}</strong>
          </div>
          <PtSwitch
            :model-value="startup.settings.startWithWindows"
            :disabled="startupSaving"
            :aria-label="t('settings.startup.withWindows')"
            @update:model-value="updateStartup({ startWithWindows: $event })"
          />
        </div>
        <div class="pt-row">
          <div class="pt-row-copy">
            <strong>{{ t('settings.startup.minimized') }}</strong>
            <small>{{ t('settings.startup.minimizedBody') }}</small>
          </div>
          <PtSwitch
            :model-value="startup.settings.startMinimized"
            :disabled="startupSaving || !startup.settings.startWithWindows"
            :aria-label="t('settings.startup.minimized')"
            @update:model-value="updateStartup({ startMinimized: $event })"
          />
        </div>
        <div class="pt-row">
          <div class="pt-row-copy">
            <strong>{{ t('settings.startup.runAsAdmin') }}</strong>
            <small>{{ t('settings.startup.runAsAdminBody') }}</small>
            <small v-if="startupNote" :class="{ note: startup.registration !== 'elevatedTask' }">{{ startupNote }}</small>
          </div>
          <button
            v-if="needsElevatedRestart"
            type="button"
            class="pt-btn pt-btn-small"
            @click="memory.restartAsAdministrator()"
          >
            {{ t('settings.startup.restartNow') }}
          </button>
          <PtSwitch
            :model-value="startup.settings.runAsAdmin"
            :disabled="startupSaving"
            :aria-label="t('settings.startup.runAsAdmin')"
            @update:model-value="updateStartup({ runAsAdmin: $event })"
          />
        </div>
      </div>
    </section>

    <section class="pt-sheet">
      <h2>{{ t('settings.groups.data') }}</h2>
      <div class="pt-panel">
        <div class="pt-row">
          <div class="pt-row-copy">
            <strong>{{ t('settings.historyLimit') }}</strong>
            <small>{{ t('settings.historyLimitStored', { count: historyCount }, historyCount) }}</small>
          </div>
          <label v-if="historyLimitValue === CUSTOM_LIMIT" class="limit">
            <input
              v-model.number="customLimit"
              class="pt-input"
              type="number"
              inputmode="numeric"
              :min="HISTORY_LIMIT_MIN"
              :max="HISTORY_LIMIT_MAX"
              step="1"
              :aria-label="t('settings.historyLimitCustomLabel')"
              @change="commitCustomLimit"
              @keydown.enter="commitCustomLimit"
            />
          </label>
          <PtSoftSelect
            class="select"
            :model-value="historyLimitValue"
            :options="historyLimitOptions"
            :aria-label="t('settings.historyLimit')"
            @update:model-value="onHistoryLimitChange"
          />
        </div>
        <div class="pt-row">
          <div class="pt-row-copy">
            <strong>{{ t('settings.dataFolder') }}</strong>
            <small>{{ t('settings.dataFolderBody') }}</small>
          </div>
          <button type="button" class="pt-btn" @click="openDataFolder">
            {{ t('settings.openFolder') }}
          </button>
        </div>
      </div>
    </section>
  </PtPageShell>
</template>

<style scoped>
.select {
  width: 150px;
  flex: none;
}
.limit input {
  width: 78px;
}
.note.note {
  color: var(--warning);
}
@media (max-width: 720px) {
  .pt-row {
    flex-wrap: wrap;
  }
}
</style>
