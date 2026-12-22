<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue';
import { useI18n } from 'vue-i18n';
import { Lock, LockOpen } from '@lucide/vue';
import PtConfirmDialog from '@/components/custom/pt-confirm-dialog.vue';
import PtDial from '@/components/custom/pt-dial.vue';
import PtPageShell from '@/components/custom/pt-page-shell.vue';
import PtSwitch from '@/components/custom/pt-switch.vue';
import {
  isModifierCode,
  sameShortcut,
  shortcutKeyLabel,
  type InputLockSettings,
  type InputLockShortcut,
  type ShortcutCheck,
  type UnlockWordCheck,
} from '@/lib/models/input-lock';
import { gaugeSegments } from '@/lib/utils/dial';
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

type BlockKey = 'blockKeyboard' | 'blockMouseButtons' | 'freezePointer';
const BLOCK_KEYS: readonly BlockKey[] = ['blockKeyboard', 'blockMouseButtons', 'freezePointer'];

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

/* The word: typed key by key, as an alternative to the shortcut. */
const wordIssue = ref<UnlockWordCheck | null>(null);

async function commitWord(event: Event) {
  const input = event.target as HTMLInputElement;
  const current = settings.value;
  if (!current) return;
  let check: UnlockWordCheck;
  try {
    check = await store.checkUnlockWord(input.value);
  } catch (error) {
    app.reportError(error);
    return;
  }
  if (check !== 'ok') {
    // Keep what was typed so it can be corrected; nothing is saved.
    wordIssue.value = check;
    return;
  }
  wordIssue.value = null;
  await store.saveSettings({ unlockWord: input.value });
  // Core stores the trimmed, lower-case form.
  input.value = store.status?.settings.unlockWord ?? '';
}

const hasWord = computed(() => !!settings.value?.unlockWord);
const lockedBody = computed(() =>
  hasWord.value ? t('inputLock.status.lockedBodyWord') : t('inputLock.status.lockedBody')
);
const confirmBody = computed(() => {
  const shortcut = shortcutKeys.value.join(' + ');
  return hasWord.value
    ? t('inputLock.confirmBodyWord', { shortcut, word: settings.value?.unlockWord ?? '' })
    : t('inputLock.confirmBody', { shortcut });
});

const confirmOpen = ref(false);
// The dialog names the shortcut and the word, so it must not stay open when the lock starts some
// other way (the shortcut or the word typed in any program).
watch(locked, (isLocked) => {
  if (isLocked) confirmOpen.value = false;
});

onMounted(() => {
  void store.startWatch();
});

onBeforeUnmount(() => {
  stopRecording();
  store.stopWatch();
});
</script>

<template>
  <PtPageShell :title="t('inputLock.title')">
    <p v-if="store.status && !store.status.available" class="pt-notice" data-tone="warning">
      {{ t('inputLock.unavailable') }}
    </p>

    <template v-else-if="settings">
      <section class="pt-stage" aria-live="polite">
        <PtDial :segments="gaugeSegments(locked ? 100 : 0)">
          <component :is="locked ? Lock : LockOpen" class="glyph" :data-on="locked || undefined" :size="50" :stroke-width="1.5" aria-hidden="true" />
        </PtDial>
        <h2>{{ locked ? t('inputLock.status.lockedTitle') : t('inputLock.status.unlockedTitle') }}</h2>
        <!-- The shortcut is shown only while unlocked: whoever sits here must not read it. -->
        <p>{{ locked ? lockedBody : t('inputLock.status.unlockedBody') }}</p>
        <div class="pt-stage-actions">
          <button v-if="locked" type="button" class="pt-btn pt-btn-large" :disabled="store.working" @click="store.unlock()">
            {{ t('inputLock.unlock') }}
          </button>
          <button
            v-else
            type="button"
            class="pt-btn pt-btn-primary pt-btn-large"
            :disabled="store.working"
            @click="confirmOpen = true"
          >
            {{ t('inputLock.lockNow') }}
          </button>
        </div>
      </section>

      <section class="pt-sheet">
        <h2>{{ t('inputLock.groups.block') }}</h2>
        <div class="pt-panel">
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('inputLock.blockKeyboard') }}</strong>
              <small>{{ t('inputLock.blockKeyboardBody') }}</small>
            </div>
            <PtSwitch
              :model-value="settings.blockKeyboard"
              :disabled="controlsDisabled || isLastBlock('blockKeyboard')"
              :aria-label="t('inputLock.blockKeyboard')"
              @update:model-value="setOption({ blockKeyboard: $event })"
            />
          </div>
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('inputLock.blockMouseButtons') }}</strong>
            </div>
            <PtSwitch
              :model-value="settings.blockMouseButtons"
              :disabled="controlsDisabled || isLastBlock('blockMouseButtons')"
              :aria-label="t('inputLock.blockMouseButtons')"
              @update:model-value="setOption({ blockMouseButtons: $event })"
            />
          </div>
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('inputLock.freezePointer') }}</strong>
              <small>{{ t('inputLock.freezePointerBody') }}</small>
            </div>
            <PtSwitch
              :model-value="settings.freezePointer"
              :disabled="controlsDisabled || isLastBlock('freezePointer')"
              :aria-label="t('inputLock.freezePointer')"
              @update:model-value="setOption({ freezePointer: $event })"
            />
          </div>
        </div>
      </section>

      <section class="pt-sheet">
        <h2>{{ t('inputLock.groups.shortcut') }}</h2>
        <div class="pt-panel">
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('inputLock.shortcut') }}</strong>
              <small v-if="recording && recordIssue" class="issue" role="alert">
                {{ t(`inputLock.check.${recordIssue}`) }}
              </small>
              <small v-else>{{ t('inputLock.shortcutBody') }}</small>
            </div>
            <span v-if="recording" class="recording" role="status">{{ t('inputLock.recording') }}</span>
            <span v-else-if="!locked" class="keys" :aria-label="shortcutKeys.join(' + ')">
              <kbd v-for="key in shortcutKeys" :key="key">{{ key }}</kbd>
            </span>
            <button v-if="recording" type="button" class="pt-btn pt-btn-small" @click="stopRecording">
              {{ t('common.cancel') }}
            </button>
            <button
              v-else
              type="button"
              class="pt-btn pt-btn-small"
              :disabled="controlsDisabled"
              @click="startRecording"
            >
              {{ t('inputLock.change') }}
            </button>
          </div>
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('inputLock.unlockWord') }}</strong>
              <small v-if="wordIssue" class="issue" role="alert">
                {{ t(`inputLock.wordCheck.${wordIssue}`) }}
              </small>
              <small v-else>{{ t('inputLock.unlockWordBody') }}</small>
            </div>
            <input
              class="pt-input word"
              :type="locked ? 'password' : 'text'"
              maxlength="40"
              autocomplete="off"
              autocapitalize="off"
              spellcheck="false"
              :value="settings.unlockWord"
              :placeholder="t('inputLock.unlockWordPlaceholder')"
              :aria-label="t('inputLock.unlockWord')"
              :disabled="controlsDisabled"
              @change="commitWord"
            />
          </div>
          <div v-if="hasWord" class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('inputLock.lockWithWord') }}</strong>
              <small v-if="store.status?.word === 'unavailable'" class="issue">
                {{ t('inputLock.lockWithWordUnavailable') }}
              </small>
              <small v-else>{{ t('inputLock.lockWithWordBody') }}</small>
            </div>
            <PtSwitch
              :model-value="settings.lockWithWord"
              :disabled="controlsDisabled"
              :aria-label="t('inputLock.lockWithWord')"
              @update:model-value="setOption({ lockWithWord: $event })"
            />
          </div>
          <div class="pt-row">
            <div class="pt-row-copy">
              <strong>{{ t('inputLock.hotkey') }}</strong>
              <small v-if="store.status?.hotkey === 'unavailable'" class="issue">
                {{ t('inputLock.hotkeyUnavailable') }}
              </small>
              <small v-else>{{ t('inputLock.hotkeyBody') }}</small>
            </div>
            <PtSwitch
              :model-value="settings.hotkeyEnabled"
              :disabled="controlsDisabled"
              :aria-label="t('inputLock.hotkey')"
              @update:model-value="setOption({ hotkeyEnabled: $event })"
            />
          </div>
        </div>
      </section>

      <section class="pt-sheet">
        <h2>{{ t('inputLock.groups.notes') }}</h2>
        <ul class="pt-notes">
          <li>{{ t('inputLock.notes.secureDesktop') }}</li>
          <li>{{ t('inputLock.notes.forgot') }}</li>
          <li v-if="!store.status?.elevated">{{ t('inputLock.notes.admin') }}</li>
          <li>{{ t('inputLock.notes.otherTools') }}</li>
          <li>{{ t('inputLock.notes.history') }}</li>
        </ul>
      </section>
    </template>

    <PtConfirmDialog
      v-model:open="confirmOpen"
      :title="t('inputLock.confirmTitle')"
      :message="confirmBody"
      :confirm-text="t('inputLock.lockNow')"
      @confirm="store.lock()"
    />
  </PtPageShell>
</template>

<style scoped>
.glyph {
  color: var(--muted-foreground);
}
.glyph[data-on] {
  color: var(--primary-ink);
}
.issue.issue {
  color: var(--destructive-ink);
}
.keys {
  display: inline-flex;
  flex: none;
  gap: 4px;
}
.keys kbd {
  min-width: 28px;
  padding: 3px 8px 4px;
  border: 1px solid color-mix(in oklab, var(--border) 70%, var(--foreground));
  border-bottom-width: 3px;
  border-radius: 5px;
  background: var(--card);
  color: var(--foreground);
  font-size: var(--text-body);
  font-weight: 600;
  line-height: 1.2;
  text-align: center;
}
.word {
  width: min(170px, 34vw);
  flex: none;
}
.recording {
  flex: none;
  color: var(--primary-ink);
  font-size: var(--text-body);
  font-weight: 600;
}
@media (max-width: 720px) {
  .pt-row {
    flex-wrap: wrap;
  }
}
</style>
