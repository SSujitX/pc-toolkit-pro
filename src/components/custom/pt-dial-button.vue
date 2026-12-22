<script setup lang="ts">
import PtDial from './pt-dial.vue';
import type { DialTone } from '@/lib/utils/dial';

/** A dial whose middle is the button that starts the scan. */
defineProps<{
  segments: readonly DialTone[];
  title: string;
  detail: string;
  highlight?: number | null;
  disabled?: boolean;
}>();
</script>

<template>
  <button type="button" class="dial-button" :disabled="disabled">
    <PtDial :segments="segments" :highlight="highlight">
      <span class="face">
        <strong>{{ title }}</strong>
        <small>{{ detail }}</small>
      </span>
    </PtDial>
  </button>
</template>

<style scoped>
.dial-button {
  display: block;
  padding: 0;
  border: 0;
  border-radius: 50%;
  background: transparent;
  cursor: pointer;
}
.dial-button:disabled {
  cursor: default;
}
.face {
  display: flex;
  width: 100%;
  height: 100%;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  border-radius: 50%;
  background: var(--primary);
  color: var(--primary-foreground);
  transition: background-color 0.14s ease;
}
.dial-button:hover:not(:disabled) .face {
  background: color-mix(in oklab, var(--primary) 88%, white);
}
.dial-button:active:not(:disabled) .face {
  background: color-mix(in oklab, var(--primary) 90%, black);
}
.dial-button:disabled .face {
  background: var(--muted);
  color: var(--muted-foreground);
}
.face strong {
  font-family: var(--font-large);
  font-size: var(--text-dial);
  font-weight: 600;
  letter-spacing: -0.015em;
  line-height: 1.1;
}
.face small {
  margin-top: 4px;
  font-size: var(--text-body);
  line-height: 1.2;
}
</style>
