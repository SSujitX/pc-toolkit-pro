<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch, type Component } from 'vue';
import { useI18n } from 'vue-i18n';
import {
  FolderOpen,
  Monitor,
  Moon,
  MousePointer2,
  MousePointerClick,
  Play,
  RefreshCw,
  Search,
  Sun,
} from '@lucide/vue';
import { NAV_ICONS, QUICK_ACTION_ICONS } from '@/components/icons/shell-icons';
import {
  PRIMARY_NAV,
  SECONDARY_NAV,
  PAGE_IDS,
  type PageId,
} from '@/lib/models/application-shell';
import {
  SEARCH_ENTRIES,
  SEARCH_GROUPS,
  SEARCH_RECENT_LIMIT,
  type SearchCommandId,
  type SearchEntry,
  type SearchGroupId,
} from '@/lib/models/command-search';
import { SettingsApi } from '@/lib/services/api-services';
import { trapDialogFocus } from '@/lib/services/dialog-focus-service';
import {
  buildSearchHaystack,
  scoreSearchMatch,
  searchTokens,
  type SearchHaystack,
} from '@/lib/utils/search-match';
import { useAppStore } from '@/stores/app-store';
import { useAppUpdateStore } from '@/stores/app-update-store';
import { useMemoryCleanerStore } from '@/stores/memory-cleaner-store';
import { useMonitorStore } from '@/stores/monitor-store';
import { useMouseJigglerStore } from '@/stores/mouse-jiggler-store';

const RECENT_KEY = 'pt-search-recent';
/** Enough to fill the list without rendering every weak match while typing. */
const RESULT_LIMIT = 40;
/** Between equally good matches the app's own pages and features come before Windows tools. */
const GROUP_BONUS: Record<SearchGroupId, number> = { pages: 30, features: 20, commands: 10, windowsTools: 0 };

const { t, te } = useI18n();
const app = useAppStore();

const query = ref('');
const activeIndex = ref(0);
const panel = ref<HTMLElement | null>(null);
const list = ref<HTMLElement | null>(null);
let releaseFocus: (() => void) | null = null;

const COMMAND_ICONS: Record<SearchCommandId, Component> = {
  cleanMemory: Play,
  startJiggler: MousePointerClick,
  stopJiggler: MousePointer2,
  checkUpdates: RefreshCw,
  openDataFolder: FolderOpen,
  themeLight: Sun,
  themeDark: Moon,
  themeSystem: Monitor,
};

const PAGE_ICONS = new Map<PageId, Component>(
  [...PRIMARY_NAV, ...SECONDARY_NAV].map((item) => [item.id, NAV_ICONS[item.icon]])
);

interface IndexedEntry {
  entry: SearchEntry;
  title: string;
  hint: string;
  icon: Component;
  haystack: SearchHaystack;
}

function iconFor(entry: SearchEntry): Component {
  const target = entry.target;
  if (target.kind === 'windowsTool') return QUICK_ACTION_ICONS[target.tool];
  if (target.kind === 'command') return COMMAND_ICONS[target.command];
  return PAGE_ICONS.get(target.page) ?? Search;
}

/** The muted text on the right: where a result leads. */
function hintFor(entry: SearchEntry): string {
  const target = entry.target;
  if (target.kind === 'windowsTool') return t('search.hints.windowsTool');
  if (target.kind === 'command') return t('search.hints.command');
  return entry.group === 'features' ? t(`navigation.${target.page}`) : t('search.hints.page');
}

/** Titles and keywords resolved once per language; typing only compares prepared strings. */
const index = computed<IndexedEntry[]>(() =>
  SEARCH_ENTRIES.map((entry) => {
    const title = t(entry.titleKey);
    const keywords = te(entry.keywordsKey) ? t(entry.keywordsKey) : '';
    return { entry, title, hint: hintFor(entry), icon: iconFor(entry), haystack: buildSearchHaystack(title, keywords) };
  })
);

function loadRecent(): string[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(RECENT_KEY) ?? '[]');
    return Array.isArray(parsed) ? parsed.filter((id): id is string => typeof id === 'string') : [];
  } catch {
    return [];
  }
}

const recentIds = ref<string[]>(loadRecent());

function rememberRecent(id: string) {
  recentIds.value = [id, ...recentIds.value.filter((other) => other !== id)].slice(0, SEARCH_RECENT_LIMIT);
  localStorage.setItem(RECENT_KEY, JSON.stringify(recentIds.value));
}

type ResultGroupId = SearchGroupId | 'recent' | 'results';

/** A visible row. A recent entry is listed twice (under Recent and in its group), so rows are
    told apart by position, not by entry. */
interface ResultRow {
  item: IndexedEntry;
  position: number;
}

interface ResultGroup {
  id: ResultGroupId;
  label: string;
  rows: ResultRow[];
}

function matchingGroups(): { id: ResultGroupId; items: IndexedEntry[] }[] {
  const tokens = searchTokens(query.value);
  if (!tokens.length) {
    const byId = new Map(index.value.map((item) => [item.entry.id, item]));
    const recent = recentIds.value
      .map((id) => byId.get(id))
      .filter((item): item is IndexedEntry => item !== undefined);
    return [
      { id: 'recent', items: recent },
      ...SEARCH_GROUPS.map((id) => ({ id, items: index.value.filter((item) => item.entry.group === id) })),
    ];
  }
  const ranked = index.value
    .map((item, order) => ({ item, order, score: scoreSearchMatch(tokens, item.haystack) }))
    .filter((hit) => hit.score > 0)
    .map((hit) => ({ ...hit, score: hit.score + GROUP_BONUS[hit.item.entry.group] }))
    .sort((a, b) => b.score - a.score || a.order - b.order)
    .slice(0, RESULT_LIMIT)
    .map((hit) => hit.item);
  return [{ id: 'results', items: ranked }];
}

const groups = computed<ResultGroup[]>(() => {
  let position = 0;
  return matchingGroups()
    .filter((group) => group.items.length)
    .map((group) => ({
      id: group.id,
      label: t(`search.groups.${group.id}`),
      rows: group.items.map((item) => ({ item, position: position++ })),
    }));
});

const rows = computed(() => groups.value.flatMap((group) => group.rows));
const activeRow = computed(() => rows.value[activeIndex.value] ?? null);

/** The current page is busy: leaving it would abandon the operation, so pages are held back. */
const navigationLocked = computed(() => app.busyPages.includes(app.currentPage));

function isDisabled(item: IndexedEntry): boolean {
  const target = item.entry.target;
  return target.kind === 'page' && navigationLocked.value && target.page !== app.currentPage;
}

function optionId(row: ResultRow): string {
  return `pt-search-option-${row.position}`;
}

watch(query, () => {
  activeIndex.value = 0;
  if (list.value) list.value.scrollTop = 0;
});

watch(activeRow, async (row) => {
  if (!row) return;
  await nextTick();
  document.getElementById(optionId(row))?.scrollIntoView({ block: 'nearest' });
});

function move(step: number) {
  const count = rows.value.length;
  if (!count) return;
  activeIndex.value = (activeIndex.value + step + count) % count;
}

function onKeydown(event: KeyboardEvent) {
  switch (event.key) {
    case 'ArrowDown':
      event.preventDefault();
      move(1);
      break;
    case 'ArrowUp':
      event.preventDefault();
      move(-1);
      break;
    case 'Home':
      if (!query.value) {
        event.preventDefault();
        activeIndex.value = 0;
      }
      break;
    case 'End':
      if (!query.value) {
        event.preventDefault();
        activeIndex.value = Math.max(0, rows.value.length - 1);
      }
      break;
    case 'Enter':
      event.preventDefault();
      if (activeRow.value) void run(activeRow.value.item);
      break;
    default:
  }
}

function runCommand(command: SearchCommandId) {
  switch (command) {
    case 'cleanMemory':
      // Same path and settings as the titlebar circle and the tray.
      void useMemoryCleanerStore().requestOptimize('tray');
      break;
    case 'startJiggler':
      app.navigate(PAGE_IDS.mouseJiggler);
      void useMouseJigglerStore().start();
      break;
    case 'stopJiggler':
      void useMouseJigglerStore().stop();
      break;
    case 'checkUpdates': {
      const updates = useAppUpdateStore();
      updates.openDialog();
      void updates.check();
      break;
    }
    case 'openDataFolder':
      SettingsApi.openAppDataFolder().catch((error: unknown) => app.reportError(error));
      break;
    case 'themeLight':
      app.setTheme('light');
      break;
    case 'themeDark':
      app.setTheme('dark');
      break;
    case 'themeSystem':
      app.setTheme('system');
      break;
  }
}

async function run(item: IndexedEntry) {
  if (isDisabled(item)) return;
  rememberRecent(item.entry.id);
  app.closeSearch();
  // Let this dialog hand focus back before another one (updates, elevation prompt) takes it.
  await nextTick();
  const target = item.entry.target;
  if (target.kind === 'page') app.navigate(target.page, target.section);
  else if (target.kind === 'windowsTool') void useMonitorStore().openAction(target.tool);
  else runCommand(target.command);
}

onMounted(() => {
  if (panel.value) releaseFocus = trapDialogFocus(panel.value, () => app.closeSearch());
});
onBeforeUnmount(() => releaseFocus?.());
</script>

<template>
  <div class="search-root" role="dialog" aria-modal="true" :aria-label="t('search.title')">
    <div class="search-overlay" @click="app.closeSearch()" />
    <div ref="panel" class="search-panel">
      <div class="search-field">
        <Search :size="18" :stroke-width="2" aria-hidden="true" />
        <input
          v-model="query"
          data-autofocus
          type="text"
          class="search-input"
          role="combobox"
          autocomplete="off"
          spellcheck="false"
          aria-autocomplete="list"
          aria-controls="pt-search-list"
          aria-expanded="true"
          :aria-activedescendant="activeRow ? optionId(activeRow) : undefined"
          :aria-label="t('search.title')"
          :placeholder="t('search.placeholder')"
          @keydown="onKeydown"
        />
      </div>

      <div id="pt-search-list" ref="list" class="search-list" role="listbox" :aria-label="t('search.title')">
        <p v-if="!rows.length" class="search-empty">{{ t('search.empty', { query: query.trim() }) }}</p>
        <template v-for="group in groups" :key="group.id">
          <div class="group-label" role="presentation">{{ group.label }}</div>
          <div
            v-for="row in group.rows"
            :id="optionId(row)"
            :key="`${group.id}:${row.item.entry.id}`"
            class="option"
            role="option"
            :class="{ active: activeIndex === row.position, disabled: isDisabled(row.item) }"
            :aria-selected="activeIndex === row.position"
            :aria-disabled="isDisabled(row.item)"
            @mousemove="activeIndex = row.position"
            @click="run(row.item)"
          >
            <component :is="row.item.icon" class="option-icon" :size="17" :stroke-width="1.8" aria-hidden="true" />
            <span class="option-title">{{ row.item.title }}</span>
            <!-- Under the "Pages" heading, "Page" on every row would only repeat it. -->
            <span class="option-hint">{{
              isDisabled(row.item) ? t('search.hints.busy') : query.trim() || row.item.entry.group !== 'pages' ? row.item.hint : ''
            }}</span>
          </div>
        </template>
      </div>

    </div>
  </div>
</template>

<style scoped>
.search-root {
  position: fixed;
  inset: 0;
  /* Above the titlebar (40), the sidebar (50) and page dialogs (80–90). */
  z-index: 95;
  display: flex;
  justify-content: center;
  align-items: flex-start;
  padding-top: min(14vh, 120px);
}
.search-overlay {
  position: absolute;
  inset: 0;
  background: rgb(0 0 0 / 24%);
}
.search-panel {
  position: relative;
  z-index: 1;
  display: flex;
  width: min(600px, calc(100vw - 48px));
  max-height: min(560px, calc(100vh - min(14vh, 120px) - 32px));
  flex-direction: column;
  overflow: hidden;
  border: 1px solid var(--border);
  border-radius: var(--radius-panel);
  background: var(--card);
  color: var(--foreground);
  box-shadow: var(--shadow-float);
}
.search-panel:focus {
  outline: none;
}
.search-field {
  display: flex;
  flex: none;
  align-items: center;
  gap: 12px;
  padding: 0 16px;
  border-bottom: 1px solid var(--border);
  color: var(--muted-foreground);
}
.search-input {
  height: 50px;
  min-width: 0;
  flex: 1;
  border: 0;
  outline: none;
  background: transparent;
  color: var(--foreground);
  font: inherit;
  font-size: var(--text-section);
}
.search-input::placeholder {
  color: var(--muted-foreground);
}
.search-list {
  min-height: 0;
  flex: 1;
  overflow-y: auto;
  padding: 4px 0 8px;
}
.group-label {
  padding: 10px 16px 4px;
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
.option {
  display: flex;
  min-height: 36px;
  align-items: center;
  gap: 12px;
  padding: 3px 16px;
  cursor: pointer;
}
.option.active {
  background: var(--primary);
  color: var(--primary-foreground);
}
.option.disabled {
  cursor: default;
  opacity: 0.55;
}
.option-icon {
  flex: none;
  color: var(--muted-foreground);
}
.option-title {
  overflow: hidden;
  min-width: 0;
  flex: 1;
  font-size: var(--text-body);
  text-overflow: ellipsis;
  white-space: nowrap;
}
.option-hint {
  flex: none;
  color: var(--muted-foreground);
  font-size: var(--text-small);
}
.option.active .option-icon,
.option.active .option-hint {
  color: inherit;
}
.search-empty {
  margin: 0;
  padding: 28px 16px;
  color: var(--muted-foreground);
  font-size: var(--text-body);
  text-align: center;
}
</style>
