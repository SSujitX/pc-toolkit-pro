<script setup lang="ts">
import { computed } from 'vue';
import { useI18n } from 'vue-i18n';
import { PanelLeftClose, PanelLeftOpen, Search } from '@lucide/vue';
import { NAV_ICONS } from '@/components/icons/shell-icons';
import {
  APP_NAME,
  PRIMARY_NAV_GROUPS,
  SECONDARY_NAV,
  type PageId,
} from '@/lib/models/application-shell';
import appLogo from '@/assets/brand/logo.png';

const { t } = useI18n();
const props = defineProps<{
  currentPage: PageId;
  busyPages: PageId[];
  /** Pages that carry an unread notice dot (Settings while an update is announced). */
  noticePages: PageId[];
  pinned: boolean;
  peeking: boolean;
}>();
const emit = defineEmits<{
  navigate: [page: PageId];
  search: [];
  togglePin: [];
  peek: [value: boolean];
}>();

const visuallyExpanded = computed(() => props.pinned || props.peeking);
const toggleLabel = computed(() =>
  props.pinned ? t('common.collapseSidebar') : t('common.expandSidebar')
);

function isBusy(page: PageId) {
  return props.busyPages.includes(page);
}

function hasNotice(page: PageId) {
  return props.noticePages.includes(page);
}

function onEnter() {
  emit('peek', true);
}

function onLeave() {
  emit('peek', false);
}
</script>

<template>
  <aside
    class="sidebar"
    :class="{
      expanded: visuallyExpanded,
      pinned,
      peeking: peeking && !pinned,
    }"
    @mouseenter="onEnter"
    @mouseleave="onLeave"
  >
    <div class="brand-block">
      <div class="brand" data-tauri-drag-region>
        <div class="brand-mark" aria-hidden="true">
          <img :src="appLogo" :alt="APP_NAME" class="brand-logo" width="32" height="32" />
        </div>
        <div class="brand-text">
          <strong>{{ APP_NAME }}</strong>
        </div>
        <button
          v-if="visuallyExpanded"
          type="button"
          class="sidebar-toggle"
          :aria-label="toggleLabel"
          :aria-expanded="pinned"
          :title="toggleLabel"
          data-tauri-drag-region="false"
          @click.stop="emit('togglePin')"
        >
          <PanelLeftClose v-if="pinned" :size="18" :stroke-width="2" />
          <PanelLeftOpen v-else :size="18" :stroke-width="2" />
        </button>
      </div>

      <button
        v-if="!visuallyExpanded"
        type="button"
        class="sidebar-toggle sidebar-toggle--rail"
        :aria-label="toggleLabel"
        :aria-expanded="false"
        :title="toggleLabel"
        @click.stop="emit('togglePin')"
      >
        <PanelLeftOpen :size="18" :stroke-width="2" />
      </button>
    </div>

    <div class="search-slot">
      <button
        type="button"
        class="nav-item search-entry"
        :title="visuallyExpanded ? undefined : t('search.open')"
        :aria-label="t('search.open')"
        aria-keyshortcuts="Control+K"
        @click="emit('search')"
      >
        <span class="nav-icon">
          <Search :size="18" :stroke-width="1.75" />
        </span>
        <span class="nav-label">{{ t('search.entry') }}</span>
        <span class="search-keys" aria-hidden="true">Ctrl K</span>
      </button>
    </div>

    <nav class="nav-scroll">
      <div v-for="group in PRIMARY_NAV_GROUPS" :key="group.id" class="nav-group">
        <div class="nav-group-label">{{ t(group.titleKey) }}</div>
        <div class="nav-group-items">
          <button
            v-for="item in group.items"
            :key="item.id"
            type="button"
            class="nav-item"
            :class="{ active: currentPage === item.id }"
            :title="visuallyExpanded ? undefined : t(`navigation.${item.id}`)"
            @click="emit('navigate', item.id)"
          >
            <span class="nav-icon">
              <component :is="NAV_ICONS[item.icon]" :size="18" :stroke-width="1.75" />
              <span v-if="isBusy(item.id)" class="nav-busy pt-spinner" />
            </span>
            <span class="nav-label">{{ t(`navigation.${item.id}`) }}</span>
          </button>
        </div>
      </div>
    </nav>

    <div class="sidebar-footer">
      <button
        v-for="item in SECONDARY_NAV"
        :key="item.id"
        type="button"
        class="nav-item"
        :class="{ active: currentPage === item.id }"
        :title="visuallyExpanded ? undefined : t(`navigation.${item.id}`)"
        @click="emit('navigate', item.id)"
      >
        <span class="nav-icon">
          <component :is="NAV_ICONS[item.icon]" :size="18" :stroke-width="1.75" />
          <span v-if="hasNotice(item.id)" class="nav-notice" aria-hidden="true" />
        </span>
        <span class="nav-label">{{ t(`navigation.${item.id}`) }}</span>
        <span v-if="hasNotice(item.id)" class="sr-only">{{ t('updates.navNotice') }}</span>
      </button>
    </div>
  </aside>
</template>

<style scoped>
.sidebar {
  position: relative;
  z-index: 30;
  display: flex;
  width: 100%;
  min-width: 0;
  height: 100%;
  flex-direction: column;
  background: var(--sidebar);
  color: var(--sidebar-foreground);
  border-right: 1px solid var(--border);
}
/* Hover peek over the rail: overlay the workspace instead of widening the layout slot. */
.sidebar.peeking {
  position: absolute;
  inset: 0 auto 0 0;
  width: var(--layout-sidebar-expanded-width);
  box-shadow: var(--shadow-float);
}

.brand-block {
  display: flex;
  flex: none;
  flex-direction: column;
  align-items: stretch;
  gap: 6px;
  padding-bottom: 4px;
}
.brand {
  display: flex;
  height: var(--layout-sidebar-brand-height);
  align-items: center;
  gap: 0;
  /* 18 + 32/2 = 34px: the mark's center lines up with the nav icons on the rail. */
  padding-inline: 18px;
}
.brand-mark {
  width: 32px;
  height: 32px;
  flex: none;
  overflow: hidden;
  border-radius: 9px;
}
/* The logo PNG has transparent padding and its own corner shape around the blue tile.
   Scale it so the tile fills the mark and let the mark's radius define one clean edge. */
.brand-logo {
  display: block;
  width: 100%;
  height: 100%;
  object-fit: cover;
  transform: scale(1.23);
}
.brand-text {
  max-width: 0;
  overflow: hidden;
  opacity: 0;
  white-space: nowrap;
}
.brand-text strong {
  font-family: var(--font-display);
  font-size: 1.0625rem;
  font-stretch: 87.5%;
  font-weight: 600;
}
.sidebar.expanded .brand {
  gap: 10px;
  padding-inline: 18px 10px;
}
.sidebar.expanded .brand-text {
  max-width: 140px;
  flex: 1;
  opacity: 1;
}

.sidebar-toggle {
  display: grid;
  width: 32px;
  height: 32px;
  flex: none;
  place-items: center;
  margin-inline-start: auto;
  border: 0;
  border-radius: var(--radius-control);
  background: transparent;
  color: var(--muted-foreground);
  cursor: pointer;
}
.sidebar-toggle:hover {
  background: color-mix(in oklab, var(--foreground) 7%, transparent);
  color: var(--sidebar-foreground);
}
.sidebar-toggle--rail {
  width: 40px;
  height: 32px;
  margin: 0 auto;
}

/* Looks like a search field, opens the global search (Ctrl+K). */
.search-slot {
  flex: none;
  padding: 0 10px 12px;
}
.search-entry,
.sidebar.expanded .search-entry {
  /* One pixel less than a nav item, so the border does not shift the icon off the rail's axis. */
  padding-inline: 11px;
  border: 1px solid color-mix(in oklab, var(--border) 80%, var(--foreground));
  color: var(--muted-foreground);
}
.search-entry:hover {
  color: var(--sidebar-foreground);
}
.search-keys {
  display: none;
  margin-inline-start: auto;
  font-size: 0.6875rem;
}
.sidebar.expanded .search-keys {
  display: inline;
}

.nav-scroll {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding: 2px 10px;
  overflow: auto;
}
.nav-group-label {
  max-height: 0;
  margin: 0;
  padding-inline: 12px;
  overflow: hidden;
  opacity: 0;
  color: var(--muted-foreground);
  font-size: 0.75rem;
}
.sidebar.expanded .nav-group-label {
  max-height: 20px;
  margin-bottom: 4px;
  opacity: 1;
}
.nav-group-items {
  display: flex;
  flex-direction: column;
  gap: 1px;
}
.nav-item {
  position: relative;
  display: flex;
  width: 100%;
  height: var(--layout-sidebar-item-height);
  align-items: center;
  gap: 0;
  border: 0;
  border-radius: var(--radius-control);
  padding: 0 12px;
  background: transparent;
  color: inherit;
  cursor: pointer;
}
.sidebar.expanded .nav-item {
  gap: 12px;
  padding-inline: 12px;
}
.nav-item:hover:not(.active) {
  background: color-mix(in oklab, var(--foreground) 6%, transparent);
}
.nav-item.active {
  background: var(--sidebar-accent);
  color: var(--sidebar-accent-foreground);
  font-weight: 600;
}
.nav-icon {
  position: relative;
  display: grid;
  width: 24px;
  height: 24px;
  place-items: center;
  flex: none;
}
.nav-busy {
  --spinner-size: 30px;
  position: absolute;
  inset: -3px;
}
.nav-notice {
  position: absolute;
  top: -1px;
  right: -2px;
  width: 8px;
  height: 8px;
  border-radius: 50%;
  background: var(--primary);
  box-shadow: 0 0 0 2px var(--sidebar);
}
.nav-label {
  max-width: 0;
  overflow: hidden;
  opacity: 0;
  white-space: nowrap;
  font-size: 0.84375rem;
}
.sidebar.expanded .nav-label {
  max-width: 160px;
  opacity: 1;
}
.sidebar-footer {
  margin-top: auto;
  display: flex;
  flex-direction: column;
  gap: 2px;
  padding: 10px;
}
</style>
