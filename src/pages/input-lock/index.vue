<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import { Info, Keyboard, Lock, LockOpen, Mouse, MousePointer2, Zap } from '@lucide/vue';
import PtConfirmDialog from '@/components/custom/pt-confirm-dialog.vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtSwitch from '@/components/custom/pt-switch.vue';
import {
  isModifierCode,
  sameShortcut,
  shortcutKeyLabel,
  type InputLockSettings,
  type InputLockShortcut,
  type ShortcutCheck,
} from '@/lib/models/input-lock';
import { useAppStore } from '@/stores/app-store';
import { useInputLockStore } from '@/stores/input-lock-store';

const { t } = useI18n();
const app = useAppStore();
const store = useInputLockStore();

const settings = computed(() => store.status?.settings ?? null);
const locked = computed(() => store.locked);
/** Settings stay fixed while locked: the active lock keeps the shortcut it started with. */
const controlsDisabled = computed(() => store.working || locked.value);

const shortcutKeys = computed(() => {
  const shortcut = settings.value?.shortcut;
  if (!shortcut) return [];
  return [
    ...(shortcut.ctrl ? [t('inputLock.keys.ctrl')] : []),
    ...(shortcut.alt ? [t('inputLock.keys.alt')] : []),
    ...(shortcut.shift ? [t('inputLock.keys.shift')] : []),
    shortcutKeyLabel(shortcut.key),
  ];
});

type BlockKey = 'blockKeyboard' | 'blockMouseButtons' | 'blockMouseMove';
const BLOCK_KEYS: readonly BlockKey[] = ['blockKeyboard', 'blockMouseButtons', 'blockMouseMove'];

/** The last enabled target cannot be switched off: a lock that blocks nothing is rejected. */
function isLastBlock(key: BlockKey): boolean {
  const current = settings.value;
  if (!current || !current[key]) return false;
  return BLOCK_KEYS.filter((k) => current[k]).length === 1;
}

function setOption(patch: Partial<InputLockSettings>) {
  void store.saveSettings(patch);
}

/* Shortcut recorder: the next non-modifier key press, with the modifiers held, is the shortcut. */
const recording = ref(false);
const recordIssue = ref<ShortcutCheck | null>(null);

function stopRecording() {
  recording.value = false;
  window.removeEventListener('keydown', onRecordKey, true);
  window.removeEventListener('blur', stopRecording);
}

function startRecording() {
  recordIssue.value = null;
  recording.value = true;
  window.addEventListener('keydown', onRecordKey, true);
  window.addEventListener('blur', stopRecording);
}

async function onRecordKey(event: KeyboardEvent) {
  event.preventDefault();
  event.stopPropagation();
  if (event.repeat) return;
  if (event.code === 'Escape') {
    stopRecording();
    return;
  }
  if (isModifierCode(event.code)) return;
  if (event.metaKey) {
    recordIssue.value = 'reserved';
    return;
  }
  const shortcut: InputLockShortcut = {
    ctrl: event.ctrlKey,
    alt: event.altKey,
    shift: event.shiftKey,
    key: event.code,
  };
  let check: ShortcutCheck;
  try {
    check = await store.checkShortcut(shortcut);
  } catch (error) {
    stopRecording();
    app.reportError(error);
    return;
  }
  if (!recording.value) return;
  if (check !== 'ok') {
    recordIssue.value = check;
    return;
  }
  stopRecording();
  if (settings.value && !sameShortcut(settings.value.shortcut, shortcut)) {
    await store.saveSettings({ shortcut });
  }
}

const confirmOpen = ref(false);

onMounted(() => {
  void store.startWatch();
});

onBeforeUnmount(() => {
  stopRecording();
  store.stopWatch();
});
</script>

<template>
  <PtPageShell :title="t('inputLock.title')" :subtitle="t('inputLock.subtitle')">
    <div class="lock-page">
      <section v-if="store.status && !store.status.available" class="card notice-card">
        <Info :size="18" :stroke-width="1.9" aria-hidden="true" />
        <p>{{ t('inputLock.unavailable') }}</p>
      </section>

      <template v-else-if="settings">
        <section class="card status-card" :class="{ locked }" aria-live="polite">
          <span class="status-icon" aria-hidden="true">
            <Lock v-if="locked" :size="22" :stroke-width="1.9" />
            <LockOpen v-else :size="22" :stroke-width="1.9" />
          </span>
          <div class="row-copy">
            <strong>{{
              locked ? t('inputLock.status.lockedTitle') : t('inputLock.status.unlockedTitle')
            }}</strong>
            <p>
              {{ locked ? t('inputLock.status.lockedBody') : t('inputLock.status.unlockedBody') }}
            </p>
          </div>
          <button
            v-if="locked"
            type="button"
            class="pt-btn"
            :disabled="store.working"
            @click="store.unlock()"
          >
            {{ t('inputLock.unlock') }}
          </button>
          <button
            v-else
            type="button"
            class="pt-btn pt-btn-primary"
            :disabled="store.working"
            @click="confirmOpen = true"
          >
            <Lock :size="16" :stroke-width="2" aria-hidden="true" />
            {{ t('inputLock.lockNow') }}
          </button>
        </section>

        <section class="group">
          <h2 class="group-label">{{ t('inputLock.groups.block') }}</h2>
          <div class="card">
            <div class="setting-row">
              <span class="row-icon" aria-hidden="true">
                <Keyboard :size="18" :stroke-width="1.9" />
              </span>
              <div class="row-copy">
                <strong>{{ t('inputLock.blockKeyboard') }}</strong>
                <p>{{ t('inputLock.blockKeyboardBody') }}</p>
              </div>
              <PtSwitch
                :model-value="settings.blockKeyboard"
                :disabled="controlsDisabled || isLastBlock('blockKeyboard')"
                :aria-label="t('inputLock.blockKeyboard')"
                @update:model-value="setOption({ blockKeyboard: $event })"
              />
            </div>
            <div class="setting-row">
              <span class="row-icon" aria-hidden="true">
                <Mouse :size="18" :stroke-width="1.9" />
              </span>
              <div class="row-copy">
                <strong>{{ t('inputLock.blockMouseButtons') }}</strong>
                <p>{{ t('inputLock.blockMouseButtonsBody') }}</p>
              </div>
              <PtSwitch
                :model-value="settings.blockMouseButtons"
                :disabled="controlsDisabled || isLastBlock('blockMouseButtons')"
                :aria-label="t('inputLock.blockMouseButtons')"
                @update:model-value="setOption({ blockMouseButtons: $event })"
              />
            </div>
            <div class="setting-row">
              <span class="row-icon" aria-hidden="true">
                <MousePointer2 :size="18" :stroke-width="1.9" />
              </span>
              <div class="row-copy">
                <strong>{{ t('inputLock.blockMouseMove') }}</strong>
                <p>{{ t('inputLock.blockMouseMoveBody') }}</p>
              </div>
              <PtSwitch
                :model-value="settings.blockMouseMove"
                :disabled="controlsDisabled || isLastBlock('blockMouseMove')"
                :aria-label="t('inputLock.blockMouseMove')"
                @update:model-value="setOption({ blockMouseMove: $event })"
              />
            </div>
          </div>
        </section>

        <section class="group">
          <h2 class="group-label">{{ t('inputLock.groups.shortcut') }}</h2>
          <div class="card">
            <div class="setting-row">
              <span class="row-icon" aria-hidden="true">
                <Lock :size="18" :stroke-width="1.9" />
              </span>
              <div class="row-copy">
                <strong>{{ t('inputLock.shortcut') }}</strong>
                <p>{{ t('inputLock.shortcutBody') }}</p>
                <span v-if="recording && recordIssue" class="row-meta issue" role="alert">
                  {{ t(`inputLock.check.${recordIssue}`) }}
                </span>
              </div>
              <div class="shortcut-control">
                <span v-if="recording" class="recording" role="status">
                  {{ t('inputLock.recording') }}
                </span>
                <span v-else class="keys" :aria-label="shortcutKeys.join(' + ')">
                  <kbd v-for="key in shortcutKeys" :key="key">{{ key }}</kbd>
                </span>
                <button
                  v-if="recording"
                  type="button"
                  class="pt-btn small-btn"
                  @click="stopRecording"
                >
                  {{ t('common.cancel') }}
                </button>
                <button
                  v-else
                  type="button"
                  class="pt-btn small-btn"
                  :disabled="controlsDisabled"
                  @click="startRecording"
                >
                  {{ t('inputLock.change') }}
                </button>
              </div>
            </div>
            <div class="setting-row">
              <span class="row-icon" aria-hidden="true">
                <Zap :size="18" :stroke-width="1.9" />
              </span>
              <div class="row-copy">
                <strong>{{ t('inputLock.hotkey') }}</strong>
                <p>{{ t('inputLock.hotkeyBody') }}</p>
                <span v-if="store.status?.hotkey === 'unavailable'" class="row-meta issue">
                  {{ t('inputLock.hotkeyUnavailable') }}
                </span>
              </div>
              <PtSwitch
                :model-value="settings.hotkeyEnabled"
                :disabled="controlsDisabled"
                :aria-label="t('inputLock.hotkey')"
                @update:model-value="setOption({ hotkeyEnabled: $event })"
              />
            </div>
          </div>
          <p v-if="locked" class="group-hint">{{ t('inputLock.lockedSettingsHint') }}</p>
        </section>

        <section class="group">
          <h2 class="group-label">{{ t('inputLock.groups.notes') }}</h2>
          <div class="card notes">
            <ul>
              <li>{{ t('inputLock.notes.running') }}</li>
              <li>{{ t('inputLock.notes.secureDesktop') }}</li>
              <li v-if="!store.status?.elevated">{{ t('inputLock.notes.admin') }}</li>
              <li>{{ t('inputLock.notes.forgot') }}</li>
              <li>{{ t('inputLock.notes.notSecurity') }}</li>
            </ul>
          </div>
        </section>
      </template>
    </div>

    <PtConfirmDialog
      v-model:open="confirmOpen"
      :title="t('inputLock.confirmTitle')"
      :message="t('inputLock.confirmBody', { shortcut: shortcutKeys.join(' + ') })"
      :confirm-text="t('inputLock.lockNow')"
      @confirm="store.lock()"
    />
  </PtPageShell>
</template>

<style scoped>
.lock-page {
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
.group-hint {
  margin: 0;
  padding-inline: 4px;
  color: var(--muted-foreground);
  font-size: 0.75rem;
}
.card {
  border: 1px solid color-mix(in oklab, var(--border) 78%, transparent);
  border-radius: 16px;
  background: var(--card);
  box-shadow: var(--shadow-card);
}
.status-card {
  display: flex;
  flex: none;
  align-items: center;
  gap: 14px;
  padding: 16px;
}
.status-card.locked {
  border-color: color-mix(in oklab, var(--primary) 45%, var(--border));
  background: color-mix(in oklab, var(--primary) 6%, var(--card));
}
.status-icon {
  display: grid;
  width: 44px;
  height: 44px;
  flex: none;
  place-items: center;
  border-radius: 12px;
  background: var(--muted);
  color: var(--muted-foreground);
}
.status-card.locked .status-icon {
  background: var(--primary);
  color: var(--primary-foreground);
}
.notice-card {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 16px;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
}
.notice-card p {
  margin: 0;
}
.setting-row {
  display: flex;
  width: 100%;
  min-height: 72px;
  align-items: center;
  gap: 14px;
  border-bottom: 1px solid color-mix(in oklab, var(--border) 70%, transparent);
  padding: 14px 16px;
}
.setting-row:last-child {
  border-bottom: 0;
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
.row-meta {
  display: block;
  margin-top: 4px;
  font-size: 0.75rem;
  line-height: 1.4;
}
.row-meta.issue {
  color: var(--warning);
}
.shortcut-control {
  display: flex;
  flex: none;
  align-items: center;
  gap: 10px;
}
.keys {
  display: inline-flex;
  align-items: center;
  gap: 4px;
}
.keys kbd {
  min-width: 26px;
  padding: 3px 7px;
  border: 1px solid var(--border);
  border-bottom-width: 2px;
  border-radius: 7px;
  background: var(--surface-soft);
  color: var(--foreground);
  font-family: inherit;
  font-size: 0.75rem;
  font-weight: 600;
  text-align: center;
}
.recording {
  color: var(--primary);
  font-size: 0.8125rem;
  font-weight: 600;
}
.small-btn {
  min-height: 30px;
  padding: 0 12px;
  font-size: 0.75rem;
}
.notes {
  padding: 12px 16px;
}
.notes ul {
  display: flex;
  flex-direction: column;
  gap: 8px;
  margin: 0;
  padding-left: 18px;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
  line-height: 1.45;
}

@media (max-width: 720px) {
  .setting-row,
  .status-card {
    flex-wrap: wrap;
  }
}
</style>
