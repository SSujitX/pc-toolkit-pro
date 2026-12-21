<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue';
import { useI18n } from 'vue-i18n';
import { EllipsisVertical, Rocket, Search } from '@lucide/vue';
import PtOperationWorkspace from '@/components/custom/pt-operation-workspace.vue';
import PtEmptyState from '@/components/custom/pt-empty-state.vue';
import PtConfirmDialog from '@/components/custom/pt-confirm-dialog.vue';
import PtSwitch from '@/components/custom/pt-switch.vue';
import { STARTUP_FILTERS, isPolicyLocked, startsWithWindows, type StartupItem } from '@/lib/models/startup';
import { useStartupStore } from '@/stores/startup-store';

const { t, locale } = useI18n();
const store = useStartupStore();

const openMenuId = ref<string | null>(null);
const deleteTarget = ref<StartupItem | null>(null);
const deleteOpen = ref(false);

function onDocumentPointer(event: PointerEvent) {
  const target = event.target as HTMLElement | null;
  if (!target?.closest('.row-menu')) openMenuId.value = null;
}
function onKey(event: KeyboardEvent) {
  if (event.key === 'Escape') openMenuId.value = null;
}
onMounted(() => {
  const sources = ['run', 'runOnce', 'startupFolder', 'scheduledTask', 'service', 'packagedApp'] as const;
  store.sourceLabels = Object.fromEntries(sources.map((s) => [s, t(`care.startup.sources.${s}`)]));
  document.addEventListener('pointerdown', onDocumentPointer);
  document.addEventListener('keydown', onKey);
  void store.ensureLoaded();
});
onBeforeUnmount(() => {
  document.removeEventListener('pointerdown', onDocumentPointer);
  document.removeEventListener('keydown', onKey);
});

const showLoading = computed(() => store.loading && !store.loaded);

const bootHeadline = computed(() => {
  const boot = store.boot;
  if (boot.access === 'available' && boot.lastBootMs != null) {
    return t('care.startup.boot.lastBoot', { seconds: Math.round(boot.lastBootMs / 1000) });
  }
  if (boot.access === 'needsAdmin') return t('care.startup.boot.needsAdmin');
  return t('care.startup.boot.unavailable');
});

const bootDetail = computed(() => {
  const at = store.boot.lastBootAtMs;
  if (store.boot.access !== 'available' || at == null) return t('care.startup.boot.impactUnknownHint');
  let when = '';
  try {
    when = new Intl.DateTimeFormat(locale.value || undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(
      new Date(at)
    );
  } catch {
    when = '';
  }
  return t('care.startup.boot.measuredAt', { when, count: store.boot.bootsRecorded }, store.boot.bootsRecorded);
});

const totalsLine = computed(() =>
  t('care.startup.summary', {
    enabled: store.enabledCount,
    total: store.items.length,
    high: store.highImpactCount,
  })
);

const noticeText = computed(() => {
  const notice = store.notice;
  if (!notice) return '';
  return t(`care.startup.notice.${notice.status}`, {
    name: notice.name,
    action: t(`care.startup.actionNames.${notice.action}`),
  });
});

function initials(name: string): string {
  const words = name.replace(/[^\p{L}\p{N} ]/gu, ' ').trim().split(/\s+/).filter(Boolean);
  return ((words[0]?.[0] ?? '?') + (words[1]?.[0] ?? '')).toUpperCase();
}

function impactLabel(item: StartupItem): string {
  if (item.impactMs != null && (item.impact === 'high' || item.impact === 'medium' || item.impact === 'low')) {
    return t('care.startup.impact.measured', {
      level: t(`care.startup.impact.${item.impact}`),
      seconds: (item.impactMs / 1000).toFixed(1),
    });
  }
  return t(`care.startup.impact.${item.impact}`);
}

function stateLabel(item: StartupItem): string {
  if (item.source === 'service' && item.serviceStart) {
    return t(`care.startup.serviceStart.${item.serviceStart}`);
  }
  return t(`care.startup.states.${item.state}`);
}

function toggleMenu(id: string) {
  openMenuId.value = openMenuId.value === id ? null : id;
}

function menuAction(item: StartupItem, action: 'delay' | 'undelay' | 'reveal' | 'delete') {
  openMenuId.value = null;
  if (action === 'reveal') {
    void store.reveal(item);
  } else if (action === 'delete') {
    deleteTarget.value = item;
    deleteOpen.value = true;
  } else {
    void store.run(item, action);
  }
}

function confirmDelete() {
  if (deleteTarget.value) void store.run(deleteTarget.value, 'delete');
  deleteTarget.value = null;
}

const adminPromptOpen = computed({
  get: () => store.adminPromptItem !== null,
  set: (open: boolean) => {
    if (!open) store.closeAdminPrompt();
  },
});
</script>

<template>
  <div class="startup">
    <PtOperationWorkspace
      v-if="showLoading"
      :status="t('care.startup.loading.title')"
      :title="t('care.startup.loading.title')"
      :source-label="t('care.startup.loading.hint')"
      :icon="Rocket"
      indeterminate
      :cancellable="false"
    />

    <template v-else>
      <header class="head">
        <div>
          <h2>{{ bootHeadline }}</h2>
          <p>
            {{ store.boot.access === 'needsAdmin' && !store.isAdmin ? t('care.startup.boot.adminHint') : bootDetail }}
            <button
              v-if="store.boot.access === 'needsAdmin' && !store.isAdmin"
              type="button"
              class="pt-link"
              :disabled="store.restartingElevated"
              @click="store.restartAsAdministrator()"
            >
              {{ t('care.startup.restartAdmin') }}
            </button>
          </p>
        </div>
        <button type="button" class="pt-btn" :disabled="store.busy" @click="store.load()">
          {{ t('care.startup.refresh') }}
        </button>
      </header>

      <div class="toolbar">
        <nav class="pt-filters" role="tablist">
          <button
            v-for="filter in STARTUP_FILTERS"
            :key="filter"
            type="button"
            role="tab"
            class="pt-filter"
            :aria-selected="store.filter === filter"
            @click="store.filter = filter"
          >
            {{ t(`care.startup.filters.${filter}`) }}
            <span class="pt-filter-count">{{ store.filterCounts[filter] }}</span>
          </button>
        </nav>
        <label class="pt-search-field">
          <Search :size="15" :stroke-width="2" aria-hidden="true" />
          <input
            v-model="store.query"
            type="search"
            :placeholder="t('care.startup.searchPlaceholder')"
            :aria-label="t('care.startup.searchPlaceholder')"
          />
        </label>
        <label class="ms-toggle" :title="t('care.startup.showMicrosoftHint')">
          <input
            type="checkbox"
            :checked="store.includeMicrosoft"
            :disabled="store.busy"
            @change="store.setIncludeMicrosoft(($event.target as HTMLInputElement).checked)"
          />
          {{ t('care.startup.showMicrosoft') }}
        </label>
      </div>

      <p
        v-if="store.notice"
        class="pt-notice"
        :data-tone="store.notice.status === 'done' ? 'success' : 'warning'"
        role="status"
        aria-live="polite"
      >
        <span class="grow">{{ noticeText }}</span>
        <button type="button" class="pt-link" @click="store.dismissNotice()">{{ t('care.startup.dismiss') }}</button>
      </p>

      <div class="list pt-panel">
        <div class="list-head">
          <span>{{ totalsLine }}</span>
          <span>{{ t('care.startup.columns.source') }}</span>
          <span>{{ t('care.startup.columns.impact') }}</span>
          <span>{{ t('care.startup.columns.status') }}</span>
          <span />
        </div>
        <ul v-if="store.visibleItems.length">
          <li
            v-for="item in store.visibleItems"
            :key="item.id"
            class="row"
            :class="{ off: !startsWithWindows(item), pending: store.pendingIds.includes(item.id) }"
          >
            <div class="name-cell">
              <span
                class="icon"
                :class="{ initials: !store.icons[item.id], plated: item.source === 'packagedApp' && store.icons[item.id] }"
                aria-hidden="true"
              >
                <img v-if="store.icons[item.id]" :src="store.icons[item.id] ?? undefined" alt="" draggable="false" />
                <template v-else>{{ initials(item.name) }}</template>
              </span>
              <span class="name-copy">
                <span class="name-line">
                  <strong :title="item.name">{{ item.name }}</strong>
                  <span v-if="item.isNew" class="pt-tag" data-tone="primary">{{ t('care.startup.badges.new') }}</span>
                  <span v-if="item.broken" class="pt-tag" data-tone="danger" :title="t('care.startup.badgeHints.broken')">
                    {{ t('care.startup.badges.broken') }}
                  </span>
                  <span
                    v-if="item.requiresAdmin && !store.isAdmin && (item.canToggle || item.canDelete)"
                    class="pt-tag"
                    :title="t('care.startup.badgeHints.admin')"
                  >{{ t('care.startup.badges.admin') }}</span>
                  <span v-if="isPolicyLocked(item)" class="pt-tag" :title="t('care.startup.badgeHints.policy')">
                    {{ t('care.startup.badges.policy') }}
                  </span>
                  <span v-else-if="item.isMicrosoft && !item.canToggle" class="pt-tag">
                    {{ t('care.startup.badges.system') }}
                  </span>
                </span>
                <small :title="item.command">{{ item.publisher || t('care.startup.unknownPublisher') }}</small>
              </span>
            </div>
            <span class="source">
              {{ t(`care.startup.sources.${item.source}`) }}
              <small>{{ t(`care.startup.scopes.${item.scope}`) }}</small>
            </span>
            <span class="impact" :data-impact="item.impact">{{ impactLabel(item) }}</span>
            <span class="status">
              <PtSwitch
                :model-value="startsWithWindows(item)"
                :aria-label="t('care.startup.toggleLabel', { name: item.name })"
                :disabled="!item.canToggle || store.pendingIds.includes(item.id) || store.loading"
                @update:model-value="store.toggle(item)"
              />
              {{ stateLabel(item) }}
            </span>
            <span class="row-menu">
              <button
                type="button"
                class="kebab"
                :aria-label="t('care.startup.moreActions')"
                :aria-expanded="openMenuId === item.id"
                :disabled="store.pendingIds.includes(item.id)"
                @click="toggleMenu(item.id)"
              >
                <EllipsisVertical :size="16" :stroke-width="2" aria-hidden="true" />
              </button>
              <div v-if="openMenuId === item.id" class="menu" role="menu">
                <button
                  v-if="item.canDelay && item.state !== 'delayed'"
                  type="button"
                  role="menuitem"
                  @click="menuAction(item, 'delay')"
                >
                  {{ item.source === 'service' ? t('care.startup.menu.delayService') : t('care.startup.menu.delay') }}
                </button>
                <button v-if="item.state === 'delayed' && item.canToggle" type="button" role="menuitem" @click="menuAction(item, 'undelay')">
                  {{ t('care.startup.menu.undelay') }}
                </button>
                <button v-if="item.targetPath && !item.broken" type="button" role="menuitem" @click="menuAction(item, 'reveal')">
                  {{ t('care.startup.menu.reveal') }}
                </button>
                <button v-if="item.canDelete" type="button" role="menuitem" class="danger" @click="menuAction(item, 'delete')">
                  {{ t('care.startup.menu.delete') }}
                </button>
                <p class="menu-command pt-path" :title="item.command">{{ item.command }}</p>
              </div>
            </span>
          </li>
        </ul>
        <PtEmptyState
          v-else-if="store.loaded"
          :title="t('care.startup.emptyTitle')"
          :description="t('care.startup.emptyBody')"
        />
      </div>
    </template>

    <PtConfirmDialog
      v-model:open="deleteOpen"
      :title="t('care.startup.deleteConfirm.title')"
      :message="t('care.startup.deleteConfirm.message', { name: deleteTarget?.name ?? '' })"
      :confirm-text="t('care.startup.deleteConfirm.confirm')"
      :cancel-text="t('care.startup.cancel')"
      destructive
      @confirm="confirmDelete"
      @cancel="deleteTarget = null"
      @dismiss="deleteTarget = null"
    />

    <PtConfirmDialog
      v-model:open="adminPromptOpen"
      :title="t('care.startup.adminPrompt.title')"
      :message="t('care.startup.adminPrompt.message', { name: store.adminPromptItem?.name ?? '' })"
      :confirm-text="t('care.startup.restartAdmin')"
      :cancel-text="t('care.startup.adminPrompt.decline')"
      @confirm="store.restartAsAdministrator()"
    />
  </div>
</template>

<style scoped>
.startup {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  gap: 10px;
  padding-bottom: 14px;
}
.head {
  display: flex;
  flex: none;
  align-items: end;
  justify-content: space-between;
  gap: 20px;
}
.head h2 {
  margin: 0;
  font-size: 1.5rem;
  line-height: 1.2;
}
.head p {
  margin: 3px 0 0;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
}
.toolbar {
  display: flex;
  flex: none;
  flex-wrap: wrap;
  align-items: center;
  gap: 8px 20px;
}
.ms-toggle {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  color: var(--muted-foreground);
  font-size: 0.8125rem;
  cursor: pointer;
}
.grow {
  flex: 1;
}
.list {
  display: flex;
  min-height: 0;
  flex: 1;
  flex-direction: column;
  overflow: hidden;
}
.list-head,
.row {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 118px 118px 168px 28px;
  align-items: center;
  gap: 14px;
  padding: 0 10px 0 14px;
}
.list-head {
  min-height: 32px;
  flex: none;
  border-bottom: 1px solid var(--border);
  color: var(--muted-foreground);
  font-size: 0.75rem;
}
.list ul {
  min-height: 0;
  flex: 1;
  margin: 0;
  padding: 0;
  overflow: auto;
  list-style: none;
}
.row {
  min-height: 48px;
  border-bottom: 1px solid color-mix(in oklab, var(--border) 60%, transparent);
  font-size: 0.8125rem;
}
.row:last-child {
  border-bottom: 0;
}
.row:hover {
  background: var(--surface-soft);
}
.row.pending {
  opacity: 0.55;
}
.row.off .name-line strong {
  color: var(--muted-foreground);
}
.name-cell {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 12px;
}
.icon {
  display: grid;
  width: 28px;
  height: 28px;
  flex: none;
  place-items: center;
}
.icon img {
  width: 24px;
  height: 24px;
  object-fit: contain;
}
/* Store logos are often white artwork made for a coloured tile. */
.icon.plated {
  border-radius: var(--radius-tag);
  background: color-mix(in oklab, var(--foreground) 62%, var(--card));
}
.icon.plated img {
  width: 20px;
  height: 20px;
}
.icon.initials {
  border-radius: var(--radius-tag);
  background: var(--muted);
  color: var(--muted-foreground);
  font-family: var(--font-display);
  font-size: 0.6875rem;
  font-weight: 600;
}
.row.off .icon {
  opacity: 0.55;
}
.name-copy {
  min-width: 0;
}
.name-line {
  display: flex;
  min-width: 0;
  align-items: center;
  gap: 6px;
}
.name-line strong {
  overflow: hidden;
  font-weight: 600;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.name-copy small,
.source small {
  display: block;
  overflow: hidden;
  color: var(--muted-foreground);
  font-size: 0.75rem;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.impact {
  color: var(--muted-foreground);
  font-variant-numeric: tabular-nums;
}
.impact[data-impact='high'],
.impact[data-impact='medium'] {
  color: var(--reclaim-ink);
  font-weight: 600;
}
.status {
  display: flex;
  align-items: center;
  gap: 10px;
}
.row-menu {
  position: relative;
}
.kebab {
  display: grid;
  width: 28px;
  height: 28px;
  place-items: center;
  border: 0;
  border-radius: var(--radius-control);
  background: transparent;
  color: var(--muted-foreground);
  cursor: pointer;
}
.kebab:hover:not(:disabled),
.kebab[aria-expanded='true'] {
  background: var(--muted);
  color: var(--foreground);
}
.menu {
  position: absolute;
  z-index: 20;
  top: calc(100% + 2px);
  right: 0;
  width: 270px;
  padding: 4px;
  border: 1px solid var(--border);
  border-radius: var(--radius-panel);
  background: var(--card);
  box-shadow: var(--shadow-float);
}
.menu button {
  display: block;
  width: 100%;
  min-height: 32px;
  padding: 0 10px;
  border: 0;
  border-radius: var(--radius-tag);
  background: transparent;
  color: inherit;
  font-size: 0.8125rem;
  text-align: left;
  cursor: pointer;
}
.menu button:hover {
  background: var(--muted);
}
.menu button.danger {
  color: var(--destructive);
}
.menu-command {
  margin: 4px 0 0;
  padding: 8px 10px 6px;
  border-top: 1px solid var(--border);
  color: var(--muted-foreground);
  font-size: 0.6875rem;
  line-height: 1.45;
  overflow-wrap: anywhere;
}
/* The last rows open their menu upwards, so it is never cut off by the list. */
.row:nth-last-child(-n + 3):nth-child(n + 4) .menu {
  top: auto;
  bottom: calc(100% + 2px);
}
@media (max-width: 960px) {
  .list-head,
  .row {
    grid-template-columns: minmax(0, 1fr) 100px 96px 150px 28px;
    gap: 10px;
  }
}
@media (max-width: 760px) {
  .list-head,
  .row {
    grid-template-columns: minmax(0, 1fr) 150px 28px;
  }
  .list-head span:nth-child(2),
  .list-head span:nth-child(3),
  .row > .source,
  .row > .impact {
    display: none;
  }
}
</style>
