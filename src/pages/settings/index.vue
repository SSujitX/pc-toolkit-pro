<script setup lang="ts">
import { computed, onMounted, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import {
  BellRing,
  ChevronRight,
  ExternalLink,
  FolderOpen,
  History,
  ListX,
  Power,
  ShieldCheck,
  PanelBottomClose,
  Languages,
  Palette,
} from '@lucide/vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtSoftSelect from '@/components/custom/pt-soft-select.vue';
import PtSwitch from '@/components/custom/pt-switch.vue';
import type { AppStartupSettings, AppStartupStatus } from '@/lib/models/app-settings';
import { useMemoryCleanerStore } from '@/stores/memory-cleaner-store';
import { APP_NAME, APP_VERSION, PAGE_IDS } from '@/lib/models/application-shell';
import { SettingsApi } from '@/lib/services/api-services';
import { useAppStore, type ThemeMode } from '@/stores/app-store';
import { useAppUpdateStore } from '@/stores/app-update-store';
import { useHistoryStore } from '@/stores/history-store';
import {
  HISTORY_LIMIT_MAX,
  HISTORY_LIMIT_MIN,
  HISTORY_LIMIT_PRESETS,
} from '@/lib/models/history';
import appLogo from '@/assets/brand/logo.png';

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

const themeOptions = computed(() => [
  { value: 'system', label: t('settings.themeSystem') },
  { value: 'light', label: t('settings.light') },
  { value: 'dark', label: t('settings.dark') },
]);

const languageOptions = computed(() => [
  { value: 'en', label: t('settings.languageEnglish') },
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

function onThemeChange(value: string | number) {
  app.setTheme(String(value) as ThemeMode);
}

function openHistory() {
  app.navigate(PAGE_IDS.history);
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
  <PtPageShell :title="t('settings.title')" :subtitle="t('settings.subtitle')">
    <div class="settings">
      <section class="group">
        <h2 class="group-label">{{ t('settings.groups.general') }}</h2>
        <div class="card">
          <div class="setting-row">
            <span class="row-icon" aria-hidden="true">
              <Languages :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('settings.language') }}</strong>
              <p>{{ t('settings.languageBody') }}</p>
            </div>
            <div class="row-control">
              <PtSoftSelect
                model-value="en"
                :options="languageOptions"
                :aria-label="t('settings.language')"
              />
            </div>
          </div>

          <div class="setting-row">
            <span class="row-icon" aria-hidden="true">
              <Palette :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('settings.theme') }}</strong>
              <p>{{ t('settings.themeBody') }}</p>
            </div>
            <div class="row-control">
              <PtSoftSelect
                :model-value="app.theme"
                :options="themeOptions"
                :aria-label="t('settings.theme')"
                @update:model-value="onThemeChange"
              />
            </div>
          </div>
        </div>
      </section>

      <section v-if="startup" class="group">
        <h2 class="group-label">{{ t('settings.groups.startup') }}</h2>
        <div class="card">
          <div class="setting-row">
            <span class="row-icon" aria-hidden="true">
              <Power :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('settings.startup.withWindows') }}</strong>
              <p>{{ t('settings.startup.withWindowsBody') }}</p>
            </div>
            <PtSwitch
              :model-value="startup.settings.startWithWindows"
              :disabled="startupSaving"
              :aria-label="t('settings.startup.withWindows')"
              @update:model-value="updateStartup({ startWithWindows: $event })"
            />
          </div>

          <div class="setting-row">
            <span class="row-icon" aria-hidden="true">
              <PanelBottomClose :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('settings.startup.minimized') }}</strong>
              <p>{{ t('settings.startup.minimizedBody') }}</p>
            </div>
            <PtSwitch
              :model-value="startup.settings.startMinimized"
              :disabled="startupSaving || !startup.settings.startWithWindows"
              :aria-label="t('settings.startup.minimized')"
              @update:model-value="updateStartup({ startMinimized: $event })"
            />
          </div>

          <div class="setting-row">
            <span class="row-icon" aria-hidden="true">
              <ShieldCheck :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('settings.startup.runAsAdmin') }}</strong>
              <p>{{ t('settings.startup.runAsAdminBody') }}</p>
              <span v-if="startupNote" class="row-meta">{{ startupNote }}</span>
              <button
                v-if="needsElevatedRestart"
                type="button"
                class="pt-btn pt-btn-primary small-btn"
                @click="memory.restartAsAdministrator()"
              >
                {{ t('settings.startup.restartNow') }}
              </button>
            </div>
            <PtSwitch
              :model-value="startup.settings.runAsAdmin"
              :disabled="startupSaving"
              :aria-label="t('settings.startup.runAsAdmin')"
              @update:model-value="updateStartup({ runAsAdmin: $event })"
            />
          </div>
        </div>
      </section>

      <section class="group">
        <h2 class="group-label">{{ t('settings.groups.support') }}</h2>
        <div class="card">
          <button type="button" class="setting-row action" @click="openDataFolder">
            <span class="row-icon" aria-hidden="true">
              <FolderOpen :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('settings.dataFolder') }}</strong>
              <p>{{ t('settings.dataFolderBody') }}</p>
            </div>
            <span class="row-link">
              {{ t('settings.openFolder') }}
              <ExternalLink :size="14" :stroke-width="2" />
            </span>
          </button>

          <button type="button" class="setting-row action" @click="openHistory">
            <span class="row-icon" aria-hidden="true">
              <History :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('settings.activityHistory') }}</strong>
              <p>{{ t('settings.activityHistoryBody') }}</p>
            </div>
            <span class="row-link">
              {{ t('settings.openHistory') }}
              <ChevronRight :size="16" :stroke-width="2" />
            </span>
          </button>

          <div class="setting-row">
            <span class="row-icon" aria-hidden="true">
              <ListX :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('settings.historyLimit') }}</strong>
              <p>
                {{ t('settings.historyLimitBody', { count: historyLimit }, historyLimit) }}
                <span class="row-meta">{{
                  t('settings.historyLimitStored', { count: historyCount }, historyCount)
                }}</span>
              </p>
            </div>
            <div class="row-control limit-control">
              <PtSoftSelect
                :model-value="historyLimitValue"
                :options="historyLimitOptions"
                :aria-label="t('settings.historyLimit')"
                @update:model-value="onHistoryLimitChange"
              />
              <label v-if="historyLimitValue === CUSTOM_LIMIT" class="limit-input">
                <input
                  v-model.number="customLimit"
                  type="number"
                  inputmode="numeric"
                  :min="HISTORY_LIMIT_MIN"
                  :max="HISTORY_LIMIT_MAX"
                  step="1"
                  :aria-label="t('settings.historyLimitCustomLabel')"
                  @change="commitCustomLimit"
                  @keydown.enter="commitCustomLimit"
                />
                <span>{{ t('settings.historyLimitUnit') }}</span>
              </label>
            </div>
          </div>
        </div>
      </section>

      <section class="group">
        <h2 class="group-label">{{ t('settings.groups.about') }}</h2>
        <div class="card">
          <button type="button" class="setting-row action" @click="updates.openDialog()">
            <img :src="appLogo" :alt="APP_NAME" class="about-mark" width="36" height="36" />
            <div class="row-copy">
              <strong>{{ t('settings.aboutTitle') }}</strong>
              <p>{{ t('settings.aboutBody') }}</p>
            </div>
            <span v-if="updates.pendingVersion" class="row-link update-pill">
              {{ t('settings.updateReady', { version: updates.pendingVersion }) }}
              <ChevronRight :size="16" :stroke-width="2" />
            </span>
            <span v-else class="row-link muted">
              {{ t('settings.versionShort', { version: displayVersion }) }}
              <ChevronRight :size="16" :stroke-width="2" />
            </span>
          </button>

          <div class="setting-row">
            <span class="row-icon" aria-hidden="true">
              <BellRing :size="18" :stroke-width="1.9" />
            </span>
            <div class="row-copy">
              <strong>{{ t('settings.autoUpdate') }}</strong>
              <p>{{ t('settings.autoUpdateBody') }}</p>
              <span v-if="updates.preferences?.skippedVersion" class="row-meta">
                {{ t('settings.skippedVersion', { version: updates.preferences.skippedVersion }) }}
                <button
                  type="button"
                  class="inline-link"
                  :disabled="updates.preferencesSaving"
                  @click="updates.savePreferences({ skippedVersion: null })"
                >
                  {{ t('settings.unskipVersion') }}
                </button>
              </span>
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
    </div>

  </PtPageShell>
</template>

<style scoped>
.settings {
  display: flex;
  flex: 1;
  min-height: 0;
  flex-direction: column;
  gap: 18px;
  max-width: 760px;
  overflow: auto;
  padding-bottom: 20px;
}
.group {
  display: flex;
  flex-direction: column;
  gap: 8px;
}
.group-label {
  margin: 0;
  padding-inline: 4px;
  color: var(--muted-foreground);
  font-size: 0.6875rem;
  font-weight: 650;
  letter-spacing: 0.06em;
  text-transform: uppercase;
}
.card {
  overflow: visible;
  border: 1px solid color-mix(in oklab, var(--border) 78%, transparent);
  border-radius: 16px;
  background: var(--card);
  box-shadow: var(--shadow-card);
}
.setting-row {
  display: flex;
  width: 100%;
  min-height: 72px;
  align-items: center;
  gap: 14px;
  border: 0;
  border-bottom: 1px solid color-mix(in oklab, var(--border) 70%, transparent);
  background: transparent;
  padding: 14px 16px;
  color: inherit;
  text-align: left;
}
.setting-row:last-child {
  border-bottom: 0;
}
.setting-row.action {
  cursor: pointer;
}
.setting-row.action:hover {
  background: color-mix(in oklab, var(--muted) 45%, transparent);
}
.row-icon {
  display: grid;
  width: 36px;
  height: 36px;
  flex: none;
  place-items: center;
  border-radius: 10px;
  background: color-mix(in oklab, var(--primary) 12%, transparent);
  color: var(--primary);
}
.about-mark {
  width: 36px;
  height: 36px;
  flex: none;
  border-radius: 10px;
  object-fit: cover;
  box-shadow: 0 1px 0 color-mix(in oklab, var(--foreground) 6%, transparent);
}
.row-copy {
  min-width: 0;
  flex: 1;
}
.row-copy strong {
  display: block;
  font-size: 0.875rem;
  font-weight: 650;
}
.row-copy p {
  margin: 3px 0 0;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  line-height: 1.4;
}
.row-control {
  width: min(180px, 38vw);
  flex: none;
}
.limit-control {
  display: flex;
  flex-direction: column;
  gap: 6px;
}
.limit-input {
  display: flex;
  align-items: center;
  gap: 8px;
  height: 36px;
  padding: 0 12px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: var(--surface-soft);
  color: var(--muted-foreground);
  font-size: 0.75rem;
}
.limit-input:focus-within {
  border-color: var(--primary);
}
.limit-input input {
  min-width: 0;
  flex: 1;
  border: 0;
  background: transparent;
  color: var(--foreground);
  font-size: 0.8125rem;
  font-variant-numeric: tabular-nums;
  outline: none;
}
.small-btn {
  min-height: 30px;
  margin-top: 8px;
  padding: 0 12px;
  font-size: 0.75rem;
}
.row-meta {
  display: block;
  margin-top: 2px;
  color: var(--muted-foreground);
  font-size: 0.75rem;
}
.row-link {
  display: inline-flex;
  flex: none;
  align-items: center;
  gap: 6px;
  color: var(--primary);
  font-size: 0.8125rem;
  font-weight: 600;
  white-space: nowrap;
}
.row-link.muted {
  color: var(--muted-foreground);
}
.update-pill {
  padding: 4px 6px 4px 10px;
  border-radius: 999px;
  background: color-mix(in oklab, var(--primary) 12%, transparent);
}
.inline-link {
  margin-left: 6px;
  padding: 0;
  border: 0;
  background: transparent;
  color: var(--primary);
  font: inherit;
  font-weight: 600;
  cursor: pointer;
}
.inline-link:hover:not(:disabled) {
  text-decoration: underline;
}

@media (max-width: 720px) {
  .setting-row {
    flex-wrap: wrap;
  }
  .row-control {
    width: 100%;
  }
  .row-link {
    margin-left: auto;
  }
}
</style>
