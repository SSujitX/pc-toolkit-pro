# Changelog

What changed for people who use PC Toolkit Pro. The text of a version is shown at the top of its GitHub release.

## Unreleased

## 3.2.6

Scans finish faster without skipping anything, Windows Disk Cleanup runs with one click, and every page has a new layout.

### New

- **Windows Disk Cleanup in one click.** Cleaner runs Windows' own cleanup steps after you confirm and shows how much space was freed. It empties the Recycle Bin too, but never touches your Downloads folder.
- **New layout.** The main button is at the top of each page, the options are below it, and nothing jumps when a scan starts.

### Faster

- **PC Care** shows its results as soon as the quick checks are done. Slow ones, such as outdated programs, add theirs to the open list.
- **Information, installed programs, startup list and disk health** open much faster.
- **Deep Cleanup** no longer waits for slow tools such as Docker. Their sizes follow later.
- **Automatic memory cleaning** waits while PC Care, Cleaner or Uninstaller is working.

### Fixed

- A crash that could happen while installed Store apps were being read.
- Very large programs were shown smaller than they are.
- CPU load on the Information page always started at 100%.
- "Skip this one" in PC Care could skip a different check than the one shown.

## 3.2.5

Two new tools, a search for everything in the app, and a new design.

### New

- **Input Lock.** Blocks the keyboard, mouse buttons and wheel while your programs keep running. Unlock with your own shortcut or by typing a word.
- **Mouse Jiggler.** Moves the pointer like a person would, with adjustable distance, speed and pauses.
- **Search (Ctrl+K).** Finds every page, setting and Windows tool.

### Changed

- New design and plainer wording on every page.
- PC Care counts the things you can act on, not the files behind them.
- Activity History also shows when Input Lock and Mouse Jiggler were used.
