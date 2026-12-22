# PC Toolkit Pro — Contribution Guidelines

These rules apply to the entire repository. More specific guidance lives in [`src/AGENTS.md`](src/AGENTS.md) and [`src-tauri/AGENTS.md`](src-tauri/AGENTS.md); a child file adds only rules for its own subtree and does not replace this file.

Thin Cursor rules under `.cursor/rules/` reinforce matching globs only. Prefer these `AGENTS.md` files over third-party-named skills or inspiration clones.

## Product and architecture

PC Toolkit Pro is a **Windows-first** Tauri 2 desktop toolkit for cleanup, memory optimization, monitoring, power control, and system information. The Vue frontend is an adapter for user interaction. Rust owns filesystem access, Win32 capabilities, scan/cleanup orchestration, memory optimization, power actions, history persistence, and typed operational results.

App name is **PC Toolkit Pro** only. Logo source of truth is root `pctoolkitpro.png` (copied/generated into `src/assets/brand/logo.png`, `public/icon.*`, and `src-tauri/icons/*` via `pnpm exec tauri icon pctoolkitpro.png`). Never ship another product’s name, logo, copy, or GPL source/assets.

Default branch is `master` (Tauri 2 + Vue 3 + Rust). Do not revive the retired Python/PyQt tree here.

Keep these domain boundaries stable:

- `cleaner`: junk/temp scan, preview, execute, cancel, progress;
- `deep-cleaner`: Deep Cleanup UI (system / application / browser / development / projects / AI) over `cleaner_deep` — embedded TOML catalog validated by gate tests, special kinds (Windows Disk Cleanup handlers, Docker build cache, Conda, unused rustup toolchains) and providers (project build artifacts, AI model stores). Smart selection above results never picks admin-only, unmeasured, project, AI, tool, Recycle Bin, or Windows.old items; confirm dialog with optional close/force-close of related apps; Windows.old only through the Previous Installations handler (never by hand); skip-and-continue, no GPL rule copies. **Drives** picker (header): the system drive is always searched (home folders + developer roots); extra fixed drives chosen there (`deep-cleanup-scope.json`) widen only the Projects provider, searched from their top-level folders minus system / program / profile / game folders — cache rules never depend on it;
- `memory`: physical/virtual stats, selectable optimize areas, auto-clean settings, tray-aligned clean;
- `care`: one PC Care scan over 11 independent categories (privacy, junk, shortcuts, registry, startup, security, protection, Windows Update, software, disk health, disk optimize), each a `CareCategory` in `care/categories/<id>.rs`; the engine (`care/engine.rs`) runs them in parallel with weighted progress, skip/stop, a Core-held last scan, checks that finish later (winget, Windows Update) and never hold the others back, id-only fixes, Auto fix (Safe + fixable + admin-allowed only) and an optional after-fix power action via `power`. Junk reuses `cleaner_deep` (system/application/browser recommended rules only; never Recycle Bin or Downloads);
- `uninstaller`: installed programs (Win32 Uninstall keys in all views + per-user Store packages), run the program's own uninstaller (optional quick/silent mode, optional restore point), then scan, review, and clean leftovers (files, registry, shortcuts, startup, services, scheduled tasks, firewall rules); forced removal for broken uninstallers;
- `power`: shutdown / restart / sleep / lock and scheduled shutdown;
- `input-lock` (sidebar group **Tools**, where further small tools belong): block the keyboard and / or mouse (every button + wheel; freezing the pointer is optional and off by default, so the pointer still moves but does nothing) until the user's shortcut is pressed or their word is typed, while programs keep running. Blocking hooks exist only while locked; settings in `input-lock.json`; the app always starts unlocked; one history record per lock;
- `mouse-jiggler` (sidebar group **Tools**): human-like pointer moves (curved, eased glides or a 1–2 px nudge), optional scroll-and-return, random pause and distance ranges, only-when-away gate, keep-awake, auto stop. Core plans and runs on the `mouse-jiggler` thread; settings in `mouse-jiggler.json`; always off at app start;
- `monitor`: live titlebar/monitor snapshot (uptime, disk, memory);
- `system_info`: full hardware/OS report for Information / export;
- `history`: operation records under app local data (`history.json`), newest first, trimmed to the user limit in `history-settings.json` (`maxRecords` 1–1000, default 100; unreadable → default; lowering it deletes older records immediately; Settings → **Keep activity history**);
- `quick_actions`: launch common Windows tools/settings (platform launch helpers);
- `window` / tray / updater: shell adapters over Core + plugins — not new product domains.
- `settings` (presentation): updates / theme / startup / data + About dialog; **Open Folder** opens `%LOCALAPPDATA%\PC Toolkit Pro\` via a Rust command (`open_app_data_folder`) — do not rely on frontend `opener:allow-open-path` alone (`opener:default` does not include it).

Do not create broad modules such as `common`, `misc`, `manager`, `optimization`, or a new service that aggregates unrelated domains. Product pages may combine domain results without moving that coordination into a giant Core service.

```
Vue pages / shell     → presentation only
lib/services/*        → invoke(), listen(), dialogs, OS/plugin APIs
Pinia stores          → one domain workflow each
src-tauri/commands/*  → validate input → call Core → map errors/events
pctoolkit-core        → scan, safety, orchestration, persistence (no Tauri)
pctoolkit-platform    → OS facts/capabilities (no product orchestration)
```

## Implementation principles

1. Prefer the smallest practical design that preserves a clear boundary. Do not add abstractions for hypothetical reuse.
2. Keep side effects at adapters and domain boundaries. Pure classification, formatting, and calculation must remain deterministic.
3. Prefer typed status, risk, capability, and reason codes across process and persistence boundaries. Free-form messages are diagnostics, not UI control flow.
4. Blocking or long work must not run on the UI/async adapter thread. Use `spawn_blocking` / `run_blocking`, emit progress, support cancel, and return typed `operationBusy` instead of deadlocking.
5. Preserve safety invariants: skip-and-continue on denied paths for default cleaner scans, protected-path awareness, explicit confirmation for destructive actions, honest elevation/skip reporting for privileged memory APIs, and safe fallback when capabilities are unavailable.
6. Never hide a compatibility or honesty regression with fake success (for example PowerShell “memory clean”), silent privilege elevation, or undocumented fallbacks.
7. Startup must stay fast: main window starts **hidden** and `show()` only after Vue mounts; no long scans or blocking filesystem work before first paint.

## Naming and text

- Rust files and modules use `snake_case`; frontend, documentation, and resource file names use `kebab-case` unless an external tool requires another format.
- Project-owned Vue components use the `pt-` prefix so ownership is recognizable as PC Toolkit Pro code.
- Source comments, logs, diagnostic codes, test names, and assertions must be clear and consistent. All code comments must use idiomatic, professional English. Comments explain reasons, risks, and non-obvious boundaries rather than restating code.
- User-facing text belongs in locale resources (`src/locales/`). Update every supported locale when contributor-visible behavior changes.
- Use stable typed enums or codes across process and persistence boundaries. Do not make UI logic infer behavior from free-form messages.

## Desktop product invariants

Calm, precise utility: neutral graphite with a trace of the logo blue, flat panels with a 1px border, light + dark + Windows theme. Radii: panel 10px, control 7px, tag 5px. Only floating things (dialogs, menus, search, toast) have a shadow.

- **Signature: the segmented dial** (`pt-dial`). Every page that does something opens with one dial, centred at the top (`.pt-stage`), with the main action inside or right under it and the options below. A segment is one item (PC Care: one per check, Deep Cleanup: one per area) or an equal share of a whole (progress, memory in use, minutes). Starting, running and finishing happen in the same place: the dial, its line and the options must not move when work starts. The drive is drawn as a block map (`pt-block-map`, `.pt-cells`), like the old Windows defragmenter.
- **Colour:** blue = in use / done (`--data` draws amounts, `--primary` fills buttons with white text, `--primary-ink` is blue text and the focus outline), amber (`--reclaim`, as text `--reclaim-ink`) = can be freed / look at this, red = failed or deletes for good, empty = free or not done. Colour never means anything else.
- **Type:** one typeface, Segoe UI (its variable successor on Windows 11), for everything including paths and keys. Hierarchy comes from weight and from one size scale; use only the `--text-*` tokens (12 meta, 13 small, 14 body, 16 section, 20 lead, 24 heading, 28 title, 32 words and values in smaller dials, 44 figure).
- **Not here:** a second typeface, monospaced text, icon tiles, stat cards, gradients, glows, coloured left stripes, uppercase tracked labels, pill badges, subtitles that repeat the title.
- **Wording:** sentence case, plain verbs, one name per thing ("Clean memory", "Deep Cleanup"). A button says what happens, an error says what to do next. No marketing words ("smart", "powerful", "honestly"), no em dashes or "·" joins, no claim that depends on a setting. Counts are things the user can act on, never the files behind them.

- **Shell:** custom titlebar (uptime / disk / memory circle / window controls) · collapsible sidebar · `PtPageShell` (`document` | `workspace`) · global search (sidebar entry and Ctrl+K).
- **Global search:** one palette over every page, the features inside pages, every Windows quick action and a few safe commands (clean memory, start / stop Mouse Jiggler, check for updates, open the data folder, theme). It only opens things: anything that deletes, locks or powers off leads to its page and that page's confirmation, never runs from a search hit. A new page, quick action or notable feature gets its search entry and keywords in the same change.
- **Alignment:** title, content and footer share one centred column (`--layout-page-max-width`, 1080px); text inside panels starts 18px from the edge. Result pages share one frame: headline with the total and the selection tools (`.pt-result-head`), the list, and a footer with what is selected and a button that counts ("Clean 10 items").
- **Density:** result rows ~48px, sidebar item ~38px, choices ~54px (name and one line of what it covers).
- **Interaction:** buttons change color/border/shadow only — never translate/scale. Confirm destructive actions. Semantic CSS tokens only (no random hex in pages).
- **When unsure:** reuse the shared classes and patterns above; do not invent a different product layout.

### Cleaner / Memory

- Default cleaner scan: **no admin required**; skip-and-continue on denied paths (temp, prefetch, recycle, related junk). Recycle Bin size matches Explorer (`SHQueryRecycleBinW`); never walk `$Recycle.Bin`.
- **Windows Disk Cleanup** (Cleaner page) runs Windows' own cleanup handlers in one go after a confirm dialog, without opening the Windows tool (Core `disk_cleanup`; freed space is measured before and after each handler). "All" never includes what the user cannot get back: the Downloads folder, File History versions, files Windows Setup could not place, recovered disk fragments, offline network files, reset (ESD) files, old drivers, language packs, and earlier Windows versions (those only as their own item in Deep Cleanup). The Recycle Bin is included and named in the confirm text. Without administrator rights the refused areas are counted and **Restart as administrator** is offered. The Windows tool itself stays available as a quick action.
- Memory Cleaner: selectable areas, live physical/virtual stats, auto-clean from **5 min** upward + free-RAM threshold; tray uses the same settings. Auto-clean is scheduled in Rust on a background thread (`memory-auto-clean`, 15 s tick, wall-clock interval counted from the last optimize of any kind, 5 min low-memory cooldown, below normal priority; a scheduled run waits while PC Care, Cleaner or Uninstaller work, because emptying the file cache makes them read everything again) — never a webview timer, which WebView2 throttles while the window is hidden in the tray. Real Win32 APIs; honest skip/log when not elevated; **no PowerShell fake**; settings in `%LOCALAPPDATA%\PC Toolkit Pro\`.
- **Clean memory** starts at once (nothing is deleted, so there is no confirm dialog). It and the titlebar circle prompt **Restart as administrator** only when needed; declining continues with honest skips. No always-on admin banner. Tray and auto-clean do not UAC-nag.

### PC Care

- Sidebar entry `care` directly above Uninstaller. Scans are read-only; categories report typed states (`clean` / `issues` / `attention` / `notApplicable` / `skipped` / `failed`) and reasons, never fake success. Issue counts are rows the user can act on (`issue_count`): 5,000 temporary files are one item, never 5,000 issues; a scan reports no changed items in history. Learned per-category timings live in `%LOCALAPPDATA%\PC Toolkit Pro\care-timings.json` (EMA; unreadable → defaults). History category `care` stores counts only. Info-item actions open Windows pages only through the allowlist `care::CARE_ACTIONS` (`open_care_action`).
- Startup Manager (Care **Startup** tab, Core `startup`): lists Run / RunOnce, Startup folders, logon/boot tasks, auto-start Win32 services and the current user's packaged (MSIX / Store) app startup tasks without admin (Microsoft tasks/services hidden by default and read-only). Disable/enable = Task Manager's `StartupApproved` marker (entry stays) / task `Enabled` / service Automatic ↔ Manual / packaged task `State` DWORD under `HKCU\…\AppModel\SystemAppData\<family>\<taskId>` (2 enabled, 1 disabled by user — what Settings → Startup apps writes; absent = manifest `Enabled` default; policy states 3/4 are read-only; no Delay / Delete for packaged tasks); previous service start + our delayed tasks in `%LOCALAPPDATA%\PC Toolkit Pro\startup-undo.json`; "new" flags from `startup-known.json` (first run = baseline). Delay = per-user entries only (disable + non-elevated logon task in `\PC Toolkit Pro Delayed`) or service Automatic (Delayed). Delete only for entries whose target is missing, after a backup in `startup-backups\`. Boot time / impact come from Diagnostics-Performance events 100–103; when that log needs admin, impact is shown as unknown. Machine-wide changes in a non-elevated process → `skippedNeedAdmin` + Restart as administrator offer.

### Uninstaller

- Sidebar entry directly under PC Care. Listing and leftover scans are read-only and need no admin; machine-wide items are marked and skipped honestly when not elevated (offer **Restart as administrator**, never silent elevation).
- The uninstaller runs via `ShellExecuteEx` (normal UAC prompt) inside a Job Object so self-copying uninstallers (Inno `_iu*.tmp`, NSIS `Un_A.exe`) are waited for. Progress is a modal dialog with the program's real icon; when the vendor window is visible it says so and offers **Show uninstaller window**. Cancel stops waiting only — it never kills the vendor uninstaller.
- Quick mode only uses documented switches (MSI `/X{code} /qb`, Inno `/SILENT`, NSIS `/S`, Squirrel `-s`, vendor `QuietUninstallString`); never auto-clicks vendor wizards.
- Leftover matching is conservative: exact normalized name or a reference into the program's install folder; generic words never match; protected roots (Windows, Program Files/ProgramData/AppData roots, profile, Start Menu roots) and folders shared with another installed program are never offered. Medium-confidence (name-only) items start unselected. Profile dot-folders (`%USERPROFILE%\.<product>`, e.g. `.lmstudio`) are matched by exact name, start unselected, and never include credential/shared folders (`.ssh`, `.aws`, `.config`, `.cargo`, …). Folders under Roaming / Local (not `Local\Programs`) / LocalLow / the profile carry `userData` ("May contain user data"). The confirm dialog shows a read-only preview of these data folders for a single program (`preview_program_related_data`, no busy lock, nothing remembered for cleaning).
- Clean resolves items by id from a Core-held scan (frontend never sends paths/keys). Files/folders → Recycle Bin; registry → `.reg` export to `%LOCALAPPDATA%\PC Toolkit Pro\uninstaller-backups\` first (no backup → no delete); locked items → delete-on-reboot only when elevated. Start Menu / pinned-taskbar children are eligible even though those folders sit under protected `AppData\Roaming\Microsoft`; folders emptied by shortcut removal are removed. Windows traces (area `traces`): Compatibility Assistant / AppCompat Layers / MuiCache values and `%SystemRoot%\Prefetch\<EXE>-<hash>.pf` files are offered only when they name the program's own executables (recorded before its uninstaller runs) or a file inside its folder, and that file no longer exists; generic installer exe names (setup.exe, unins000.exe, …) are never matched; Prefetch deletion re-checks a plain `.pf` directly in the Prefetch folder and needs admin. No kernel drivers, no third-party rule databases.
- Programs removed by another uninstaller are detected by diffing the inventory snapshot `%LOCALAPPDATA%\PC Toolkit Pro\uninstaller-inventory.json` (cache: unreadable → rebuild; first run is baseline only) and offered as "Scan leftovers" / "Dismiss". Programs removed or cleaned by the app itself are forgotten so they never show there.

### Input Lock

- Sidebar group **Tools**, entry `inputLock`. One shortcut (Ctrl / Alt / Shift + a letter, digit or F1–F12; Core `check_shortcut` is the single policy) locks and unlocks. The global lock hotkey is opt-in (`hotkeyEnabled`, default off); unlocking never depends on it because the keyboard hook itself watches for the shortcut. An optional **word** (`unlockWord`: 4–32 letters / digits, Core `check_unlock_word`) unlocks when typed while locked and, with `lockWithWord` (default on, no effect without a word), also locks from any program. Locking by word needs a listening keyboard hook while unlocked, so: no word or switch off → no hook; the hook never swallows a key; it keeps only how many letters have matched, never what was typed; nothing about typing is logged, stored or sent. It must not lock by accident: the word starts after a pause or a non-letter key, not inside a longer word, and never from Ctrl / Alt / Win combinations or a held key.
- Honesty: it is a convenience lock, not security. The page states that Ctrl+Alt+Del and Win+L cannot be blocked, that elevated windows keep receiving input unless the app is elevated, that programs reading the keyboard directly (raw input) can still react to their own hotkeys, and that sign-out / restart is the way back in. Never claim otherwise, never persist the locked state, and never show the shortcut or the unlock word on screen while locked.
- Safety invariants: a lock that blocks nothing or has an invalid shortcut is rejected (file → defaults); settings cannot change while locked (`operationBusy`); **Lock now** asks for confirmation and names the shortcut; the hook callbacks only run pure tracker code (no IPC, no I/O) because Windows drops slow hooks. While locked the hooks are re-installed every second: Windows calls the newest low-level hook first, so a launcher / hotkey tool / input method that hooks the keyboard after the lock began would otherwise handle keys (for example the Windows key) before the lock swallows them.
- History: every lock adds one `inputLock` record when it ends (duration, what was locked, counts of blocked key presses / clicks / scroll steps). Counts only — never which keys, never the shortcut or the unlock word.

### Mouse Jiggler

- Sidebar group **Tools**, entry `mouseJiggler`. Input goes through `SendInput` (real idle-timer reset); never `SetCursorPos`-only fakes, never clicks or key presses.
- Honesty: a move the user interrupts is dropped at once and not counted; a move Windows ignored (elevated window in front of a non-elevated app) is reported as `blocked`, never as success; the page says that the input is marked as generated and can be detected. Do not add drivers or tricks to hide that.
- Every move ends on screen, scrolling always returns the page (net zero), and the Input Lock mouse hook lets the jiggler's tagged events through so both tools work together.
- History: every run adds one `mouseJiggler` record when it stops (duration, accepted moves, stop reason; `completedWithWarnings` when the last move was ignored by Windows, `failed` when the pointer could not be read).

### Tray / Information / Updates / Power / Shell

- Tray + hide-to-tray until Exit (Python-era behavior). Close / Alt+F4 hides; Exit quits. While hidden, WebView2 runs with `MemoryUsageTargetLevel = Low` (`src-tauri/src/webview_memory.rs`); show / focus restores `Normal`. Release builds use `[profile.release]` (LTO, 1 codegen unit, strip; panic stays unwind for Care's `catch_unwind`).
- Settings → Startup & administrator (`app-settings.json`): **Start with Windows** = per-user `Run` value `"<exe>" --autostart`; **Start minimized to tray** = stay hidden only when started with `--autostart`; **Always run as administrator** = early relaunch through the normal UAC prompt (declining continues unelevated; skipped when another instance is already running). Only when the user enables both Start with Windows and Always run as administrator does the app register a per-user logon task with highest privileges (`\PC Toolkit Pro\Start at sign-in (administrator)`), created from an elevated process — this explicit opt-in is the one allowed no-prompt elevation. Registration is reconciled on every start (`plan_registration` is pure + tested).
- Tray icon is created at **Rust startup** (stable id `pctoolkit-main-tray`) with a real icon; Vue attaches the menu after mount. Capabilities need `core:tray:default`, `core:menu:default`, and `core:image:default`.
- Titlebar memory circle is **click-to-optimize** (same Memory Cleaner settings/path as tray clean) and must refresh immediately after optimize. Live RAM % uses the same Task-Manager-consistent load (`GetPerformanceInfo` via `memory_stats()`) as Memory Cleaner / tray / WMC / IObit and polls about once per second. Do not spawn `nvidia-smi` on every titlebar poll (late replies can pin a stale higher %).
- No flashing console when collecting system info.
- Information reads all hardware facts natively and at the same time (WMI, never PowerShell). The load emits staged progress (metrics → hardware → GPU → assemble); UI uses the shared working view (`PtOperationWorkspace`, same as Cleaner / Memory).
- Power schedule: after confirm, show a live countdown with **Cancel shutdown** (`shutdown /a`); power actions check Windows exit status (no fire-and-forget success).
- App updates use `@tauri-apps/plugin-updater` with signed release artifacts and GitHub `latest.json` — not “open releases URL” as the primary Check for Updates path. A Rust background check (`app-update-check` thread: ~15 s after launch, then every 6 h, back-off on failure) announces a newer build; the shell then shows a titlebar update chip (version → background download % → install / restart), a dot on Settings until the update is opened once, and a top tray item. Nothing downloads or installs without a click. Settings → **Check for updates automatically** and **Skip version** persist in `%LOCALAPPDATA%\PC Toolkit Pro\update-settings.json`; a manual check always shows what it finds. The dialog renders release notes as plain text (`lib/utils/release-notes.ts`) and always links to the GitHub release, because `latest.json` carries only the version line.
- Windows NSIS installer uses **`currentUser`** install mode: `%LOCALAPPDATA%\PC Toolkit Pro\` with Start Menu entry + `uninstall.exe` (no admin required to install). Main binary name `PCToolkitPro.exe`.
- GitHub Release title uses **`PC Toolkit Pro vX.Y.Z`**. Uploaded files keep that display label, but GitHub stores names with spaces as dots (`PC.Toolkit.Pro.vX.Y.Z.Setup.exe`). `latest.json` must use the stored name or the in-app updater 404s.
- Operator release: **Actions → Release → Run workflow** with bump `current | patch | minor | major` (from root `VERSION`, no free-typed semver). Workflow syncs packages, commits, tags `vX.Y.Z`, builds Windows setup + portable, and publishes the release text plus `latest.json`.
- Release text: `CHANGELOG.md` holds a short plain summary per version (one line, then **New** / **Faster** / **Fixed** with a few bullets about what people notice, never commit subjects). A change people notice adds its line under `## Unreleased` in the same change; the release job gives that text the version number and puts it on top of the GitHub release, with the downloads and all commits (folded, bold `type(scope):`) below.

## Repository hygiene

- Existing and untracked changes belong to the user unless proven otherwise. Do not overwrite, delete, reformat, or include unrelated changes in a commit.
- Do not edit generated or third-party source to implement application-wide behavior.
- Import project-owned business modules from concrete files. Do not add business barrel files unless a tool genuinely requires one.
- Do not commit credentials, private signing keys (`.tauri/*.key`), personal file contents, raw private paths in Markdown, build outputs, or local dependency directories.
- Logs and diagnostics must not expose raw filesystem paths, file contents, installation identifiers, or unrelated user-specific metadata. Prefer operation IDs, counts, timings, typed reason codes, and error digests.
- Do not push commits or open PRs unless the user explicitly asks. A request to commit does not authorize push.
- Optional reference trees under `test_inspiration/` (gitignored) are for **behavior/UX patterns only**. Do **not** copy GPL source, names, logos, or assets into the product.

## Workflow

1. Read the nearest `AGENTS.md` before changing code.
2. Inspect the worktree and establish a behavior baseline proportional to risk.
3. Write a concise implementation plan for multi-step work and keep it updated when scope changes.
4. Keep structural moves separate from behavior changes whenever review would otherwise become ambiguous.
5. Validate on Windows when the change touches Win32, NSIS, tray, elevation, or installer behavior. If the environment lacks MSVC/`link.exe`, use GitHub Actions for real `.exe` builds and document what was not validated locally.
6. Review the final diff for correctness, safety, honesty of privileged paths, naming, locales, and stale documentation before committing.
7. **Keep AGENTS.md current:** when the change adds a domain, command/event, store, safety/honesty rule, persistence path, tray/updater/shell invariant, or validation requirement, update root [`AGENTS.md`](AGENTS.md) and the matching child ([`src/AGENTS.md`](src/AGENTS.md) and/or [`src-tauri/AGENTS.md`](src-tauri/AGENTS.md)) in the **same** change. Skip AGENTS edits for typo-only, format-only, or one-off fixes that do not change documented invariants. Cursor rule: `.cursor/rules/agents-md-sync.mdc`.

## Required validation

Run the smallest applicable checks during development and the complete checks before submitting a change or preparing a release:

```sh
pnpm exec vue-tsc --noEmit
pnpm build
cargo test --manifest-path src-tauri/Cargo.toml -p pctoolkit-core
```

UI-only preview: `pnpm dev`. Full desktop: `pnpm tauri:dev` / `pnpm tauri:build` when the local toolchain can link.

Prefer GitHub Actions for real Windows installers when local MSVC is missing (`.github/workflows/tauri-build.yml`, `.github/workflows/release-windows.yml`).

Tests must not write to the app data of the person who runs them (`%LOCALAPPDATA%\PC Toolkit Pro\`): point `LOCALAPPDATA` at a folder of their own first.

Tests are required for high-risk logic, persistence, safety boundaries, memory optimize outcomes, and regressions. Ordinary presentation-only changes may rely on type, build, and interaction checks when an automated test would not add meaningful confidence.

## Public guidance

- Keep contributor guidance concise and place domain-specific instructions near the code they govern. Child `AGENTS.md` files own subtree detail.
- README screenshots come from `pnpm screenshots:readme` (`scripts/capture-readme-screenshots.mjs` + sample data in `scripts/readme-demo-backend.js`), never from a real PC: program lists, paths and user names are private. Retake them when a shown page changes, and keep the README feature list in step with the app.
- Do not commit private research, raw machine reports, credentials, or private release tooling. Durable architecture decisions may be documented publicly when they help contributors.
- Update public guidance in the same change when contributor-visible behavior or validation changes (new domains, commands, safety rules, persistence, tray/updater, or required checks). Typo-only and one-off bug fixes without invariant changes do not require AGENTS edits.

## Learned User Preferences

- When the `github-accurate-commits` skill is attached or requested, prefer one short conventional commit per file (a source file may share a commit with its matching test for the same change).
- Do not add `Co-authored-by` Cursor/Codex trailers to commits; strip them if a hook injects them when the user objects.
- Keep the product MIT-licensed; do not switch to GPL/GNU to match inspiration clones unless the user explicitly relicenses.
- Match inspiration soft-density UI and professionalism, but keep PC Toolkit Pro branding and aim to exceed the reference apps rather than pixel-clone them.
- The user rejects generated-looking design and copy ("AI slop"): keep the product's own look and plain wording described under **Desktop product invariants**.
- Pages that do something have their main action centred at the top and the options below it, in one typeface and with everything on the same edges. The user judges screens as a person would: size, spacing and alignment must look deliberate.
- Shared operation/loading spinners should be circular and continuously rotating (activity indicator), not a rounded square frame or progress-stepped spin.

## Learned Workspace Facts

- The project license is MIT, not GPL (unlike MangoDisk / some inspiration trees under `test_inspiration/`).
- With `createUpdaterArtifacts` enabled, CI must provide `TAURI_SIGNING_PRIVATE_KEY` (and password if configured) to both `release-windows.yml` and `tauri-build.yml`, or the build fails after packaging despite a successful EXE/NSIS step.
- On Windows runners, write the key to a temp file and set `TAURI_SIGNING_PRIVATE_KEY` from that file in the **build** step. Do not use PowerShell `Out-File -Encoding utf8` for `GITHUB_ENV` (UTF-8 BOM breaks the variable name); use `Add-Content -Encoding utf8NoBOM` or append without a BOM.
- The CI updater private key must match `plugins.updater.pubkey` in Tauri config; a wrong password fails key decode, and a mismatched keypair warns and will not verify updates at runtime.
- Dual macOS support is feasible for shared shell/updater patterns, but Memory Cleaner Win32 optimize areas stay Windows-only; do not fake Mac feature parity for those APIs.
