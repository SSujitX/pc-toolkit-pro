<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import { ChevronDown } from '@lucide/vue';
import { formatBytes } from '@/lib/utils/format';
import type { DeepCleanupDrive } from '@/lib/models/deep-cleaner';

const props = defineProps<{
  drives: DeepCleanupDrive[];
  disabled?: boolean;
}>();

const emit = defineEmits<{
  toggle: [letter: string, selected: boolean];
}>();

const { t } = useI18n();
const open = ref(false);
const root = ref<HTMLElement | null>(null);

const selectedLetters = computed(() =>
  props.drives.filter((d) => d.selected).map((d) => `${d.letter}:`)
);
const buttonLabel = computed(() =>
  selectedLetters.value.length
    ? t('deepCleaner.drives.button', { drives: selectedLetters.value.join(', ') })
    : t('deepCleaner.drives.buttonEmpty')
);

function driveName(drive: DeepCleanupDrive): string {
  const name = drive.label || t('deepCleaner.drives.localDisk');
  return `${name} (${drive.letter}:)`;
}

function onToggle(drive: DeepCleanupDrive) {
  if (drive.system || props.disabled) return;
  emit('toggle', drive.letter, !drive.selected);
}

function onDocumentPointer(event: PointerEvent) {
  if (open.value && root.value && !root.value.contains(event.target as Node)) open.value = false;
}

function onKey(event: KeyboardEvent) {
  if (event.key === 'Escape' && open.value) {
    open.value = false;
    event.stopPropagation();
  }
}

onMounted(() => document.addEventListener('pointerdown', onDocumentPointer, true));
onBeforeUnmount(() => document.removeEventListener('pointerdown', onDocumentPointer, true));
</script>

<template>
  <div ref="root" class="drives" @keydown="onKey">
    <button
      type="button"
      class="pt-btn"
      :disabled="disabled || !drives.length"
      :aria-expanded="open"
      aria-haspopup="true"
      @click="open = !open"
    >
      {{ buttonLabel }}
      <ChevronDown :size="14" :stroke-width="2" aria-hidden="true" />
    </button>

    <div v-if="open" class="menu" role="group" :aria-label="t('deepCleaner.drives.title')">
      <h3>{{ t('deepCleaner.drives.title') }}</h3>
      <label v-for="drive in drives" :key="drive.letter">
        <input
          type="checkbox"
          :checked="drive.selected"
          :disabled="drive.system || disabled"
          @change="onToggle(drive)"
        />
        <span>
          <strong>{{ driveName(drive) }}</strong>
          <small>
            {{
              drive.system
                ? t('deepCleaner.drives.always')
                : t('deepCleaner.drives.space', { free: formatBytes(drive.freeBytes), total: formatBytes(drive.totalBytes) })
            }}
          </small>
        </span>
      </label>
      <p>{{ t('deepCleaner.drives.hint') }}</p>
    </div>
  </div>
</template>

<style scoped>
.drives {
  position: relative;
}
.menu {
  position: absolute;
  z-index: 30;
  top: calc(100% + 4px);
  right: 0;
  width: 310px;
  padding: 12px 0;
  border: 1px solid var(--border);
  border-radius: var(--radius-panel);
  background: var(--card);
  box-shadow: var(--shadow-float);
}
.menu h3 {
  margin: 0 14px 6px;
  font-size: var(--text-section);
}
.menu label {
  display: flex;
  min-height: 42px;
  align-items: center;
  gap: 12px;
  padding: 4px 14px;
  cursor: pointer;
}
.menu label:has(input:enabled):hover {
  background: var(--surface-soft);
}
.menu strong {
  display: block;
  font-size: var(--text-body);
  font-weight: 600;
}
.menu small,
.menu p {
  color: var(--muted-foreground);
  font-size: var(--text-small);
  line-height: 1.5;
}
.menu p {
  margin: 8px 14px 0;
}
</style>
