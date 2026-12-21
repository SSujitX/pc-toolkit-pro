import { defineStore } from 'pinia';
import { PAGE_IDS, type PageId, createSidebarLayoutState } from '@/lib/models/application-shell';
import type { PageSectionId } from '@/lib/models/command-search';
import { appErrorCode, type AppErrorCode } from '@/lib/utils/errors';

export type ThemeMode = 'light' | 'dark' | 'system';

/** Latest error shown by the shell toast. `id` changes on every report so repeats re-show. */
export interface AppErrorNotice {
  id: number;
  code: AppErrorCode;
}

function resolveTheme(theme: ThemeMode): 'light' | 'dark' {
  if (theme === 'system') {
    return window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
  }
  return theme;
}

export const useAppStore = defineStore('app', {
  state: () => ({
    currentPage: PAGE_IDS.monitor as PageId,
    /** A place inside a page that was asked for along with it; the page takes it once. */
    pageSection: null as { page: PageId; section: PageSectionId } | null,
    /** The global search (Ctrl+K) is open. */
    searchOpen: false,
    theme: 'light' as ThemeMode,
    /** When true, sidebar stays expanded. When false, rail + hover peek. */
    sidebarPinned: createSidebarLayoutState(
      typeof window !== 'undefined' ? window.innerWidth : 1280
    ).expanded,
    /** Temporary expand while hovering an unpinned rail. */
    sidebarPeeking: false,
    busyPages: [] as PageId[],
    lastError: null as AppErrorNotice | null,
    errorSeq: 0,
    mediaUnbind: null as (() => void) | null,
  }),
  getters: {
    sidebarExpanded(state): boolean {
      return state.sidebarPinned || state.sidebarPeeking;
    },
  },
  actions: {
    loadSettings() {
      const raw = localStorage.getItem('pt-theme') as ThemeMode | null;
      const theme =
        raw === 'light' || raw === 'dark' || raw === 'system' ? raw : 'light';
      this.setTheme(theme);
      const pinned = localStorage.getItem('pt-sidebar-expanded');
      if (pinned != null) this.sidebarPinned = pinned === '1';
      else this.sidebarPinned = true;
      this.sidebarPeeking = false;
    },
    setTheme(theme: ThemeMode) {
      this.theme = theme;
      localStorage.setItem('pt-theme', theme);
      this.applyResolvedTheme();
      this.bindSystemTheme();
    },
    applyResolvedTheme() {
      document.documentElement.dataset.theme = resolveTheme(this.theme);
    },
    bindSystemTheme() {
      this.mediaUnbind?.();
      this.mediaUnbind = null;
      if (this.theme !== 'system') return;
      const mq = window.matchMedia('(prefers-color-scheme: dark)');
      const onChange = () => this.applyResolvedTheme();
      mq.addEventListener('change', onChange);
      this.mediaUnbind = () => mq.removeEventListener('change', onChange);
    },
    navigate(page: PageId, section?: PageSectionId) {
      if (this.busyPages.includes(this.currentPage) && page !== this.currentPage) {
        return;
      }
      this.pageSection = section ? { page, section } : null;
      this.currentPage = page;
    },
    /** Called by a page that has sections: returns the requested one, once. */
    takePageSection(page: PageId): PageSectionId | null {
      if (this.pageSection?.page !== page) return null;
      const section = this.pageSection.section;
      this.pageSection = null;
      return section;
    },
    openSearch() {
      this.searchOpen = true;
    },
    closeSearch() {
      this.searchOpen = false;
    },
    /** Click the brand toggle: pin open or collapse to rail. */
    toggleSidebarPin() {
      this.sidebarPinned = !this.sidebarPinned;
      this.sidebarPeeking = false;
      localStorage.setItem('pt-sidebar-expanded', this.sidebarPinned ? '1' : '0');
    },
    /** @deprecated use toggleSidebarPin */
    toggleSidebar() {
      this.toggleSidebarPin();
    },
    setSidebarPeek(peeking: boolean) {
      if (this.sidebarPinned) {
        this.sidebarPeeking = false;
        return;
      }
      this.sidebarPeeking = peeking;
    },
    setBusy(page: PageId, busy: boolean) {
      if (busy && !this.busyPages.includes(page)) this.busyPages.push(page);
      if (!busy) this.busyPages = this.busyPages.filter((p) => p !== page);
    },
    /** Surface an error in the shell toast by typed code (raw messages / paths are never shown). */
    reportError(error: unknown) {
      const code = appErrorCode(error);
      if (code === 'operationCancelled') return;
      this.errorSeq += 1;
      this.lastError = { id: this.errorSeq, code };
    },
    dismissError(id?: number) {
      if (id == null || this.lastError?.id === id) this.lastError = null;
    },
  },
});
