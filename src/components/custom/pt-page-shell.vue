<script setup lang="ts">
withDefaults(
  defineProps<{
    title: string;
    subtitle?: string;
    contentMode?: 'document' | 'workspace';
  }>(),
  { subtitle: undefined, contentMode: 'document' }
);
</script>

<template>
  <section class="pt-page-shell" :data-mode="contentMode">
    <header class="pt-page-header" data-tauri-drag-region>
      <div class="pt-page-heading" data-tauri-drag-region>
        <h1 data-tauri-drag-region>{{ title }}</h1>
        <p v-if="subtitle" data-tauri-drag-region>{{ subtitle }}</p>
      </div>
      <div class="pt-page-actions" data-tauri-drag-region="false">
        <slot name="actions" />
      </div>
    </header>
    <div class="pt-page-content" :class="`pt-page-content--${contentMode}`">
      <slot />
    </div>
    <footer v-if="$slots.footer" class="pt-page-footer">
      <slot name="footer" />
    </footer>
  </section>
</template>

<style scoped>
.pt-page-shell {
  display: flex;
  width: 100%;
  height: 100%;
  min-height: 0;
  flex-direction: column;
  /* Leave room under the full-width titlebar drag strip */
  padding-top: var(--layout-titlebar-height);
}
/* Title, content and footer share one centred column. Padding instead of a max-width, so the
   scrollbar stays at the window edge. */
.pt-page-header,
.pt-page-content,
.pt-page-footer {
  padding-inline: max(var(--layout-page-padding-inline), (100% - var(--layout-page-max-width)) / 2);
}
.pt-page-header {
  display: grid;
  min-height: var(--layout-page-header-height);
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  gap: 16px;
  flex: none;
  padding-bottom: 12px;
  cursor: default;
}
.pt-page-heading h1 {
  margin: 0;
  font-size: var(--text-title);
  line-height: 1.2;
  user-select: none;
}
.pt-page-heading p {
  margin: 2px 0 0;
  color: var(--muted-foreground);
  font-size: var(--text-body);
  font-variant-numeric: tabular-nums;
  user-select: none;
}
.pt-page-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
  align-items: center;
  justify-content: flex-end;
  justify-self: end;
}
.pt-page-actions:empty {
  display: none;
}

@media (max-width: 960px) {
  .pt-page-header {
    grid-template-columns: minmax(0, 1fr);
  }
  .pt-page-actions {
    width: 100%;
    justify-content: flex-end;
  }
}
.pt-page-content {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  gap: 16px;
  overflow: auto;
  padding-bottom: 28px;
}
/* The view inside scrolls by itself and brings its own space at the end. */
.pt-page-content--workspace {
  overflow: hidden;
  padding-bottom: 0;
}
.pt-page-footer {
  display: flex;
  flex: none;
  justify-content: flex-end;
  gap: 10px;
  min-height: var(--layout-action-bar-height);
  align-items: center;
  padding-bottom: 14px;
}
</style>
