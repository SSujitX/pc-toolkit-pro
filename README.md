# PC Toolkit Pro

**Windows PC cleaner · PC care scan · app uninstaller · RAM / memory optimizer · startup manager · system monitor · power tools · input lock · mouse jiggler**

<p align="center">
  <img src="src/assets/brand/logo.png" alt="PC Toolkit Pro — Windows system cleaner and memory optimizer logo" width="128" />
</p>

**Free Windows system utility.** Check the whole PC in one scan, uninstall apps with their leftovers, clean junk and developer caches, free RAM, manage startup apps, watch CPU, disk and GPU, schedule a shutdown, lock the keyboard and mouse, and keep the PC awake. It runs as a desktop app and from the system tray.

![Latest release](https://img.shields.io/github/v/release/SSujitX/pc-toolkit-pro?style=for-the-badge&cacheSeconds=3600&label=Release&color=0ea5e9)![MIT License](https://img.shields.io/github/license/SSujitX/pc-toolkit-pro?style=for-the-badge&cacheSeconds=3600&color=22c55e)![Windows build status](https://img.shields.io/github/actions/workflow/status/SSujitX/pc-toolkit-pro/tauri-build.yml?branch=master&style=for-the-badge&cacheSeconds=3600&label=Windows%20Build)![GitHub stars](https://img.shields.io/github/stars/SSujitX/pc-toolkit-pro?style=for-the-badge&cacheSeconds=3600&color=f59e0b)

![Windows 10 and Windows 11](https://img.shields.io/badge/Platform-Windows_10%2F11-0078D6?style=flat-square&logo=windows&logoColor=white)![Tauri 2](https://img.shields.io/badge/Tauri-2-FFC131?style=flat-square&logo=tauri&logoColor=black)![Vue 3](https://img.shields.io/badge/Vue-3-42b883?style=flat-square&logo=vuedotjs&logoColor=white)![Rust](https://img.shields.io/badge/Rust-stable-DEA584?style=flat-square&logo=rust&logoColor=black)![TypeScript](https://img.shields.io/badge/TypeScript-5-3178C6?style=flat-square&logo=typescript&logoColor=white)![Tailwind CSS 4](https://img.shields.io/badge/UI-Tailwind_CSS_4-38BDF8?style=flat-square&logo=tailwindcss&logoColor=white)![Download from GitHub Releases](https://img.shields.io/badge/Downloads-GitHub_Releases-181717?style=flat-square&logo=github)

**[Download PC Toolkit Pro for Windows](https://github.com/SSujitX/pc-toolkit-pro/releases/latest)** · [Features](#features) · [Develop](#develop) · [Build](#build)

---



## Why PC Toolkit Pro?

**PC Toolkit Pro** is a lightweight **Windows PC cleaner** and **system manager** for everyday maintenance. Scans only read; you see every item with its size and decide what is deleted. Anything that needs administrator rights is marked, and skipped with a reason when the app does not have them.

It is built with **Tauri 2, Vue 3 and Rust**, so there is no Electron runtime. Updates are signed and installed from inside the app.

> **Inspiration (patterns only):** dense desktop cleanup chrome akin to [MangoDisk](https://github.com/harry0703/MangoDisk), plus Windows memory-clean workflows akin to [Win Memory Cleaner](https://github.com/IgorMundstein/WinMemoryCleaner) — original PC Toolkit Pro code, branding, and MIT license.

---



## Screenshots

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="images/screenshot3.png"><img src="images/screenshot3.png" alt="PC Toolkit Pro Deep Cleanup: Windows, app, browser, developer, project and AI model files with their sizes" /></a>
      <br /><sub><b>Deep Cleanup.</b> Everything it found, with sizes, before you clean.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="images/screenshot2.png"><img src="images/screenshot2.png" alt="PC Toolkit Pro PC Care scan in the dark theme, with one ring segment per check" /></a>
      <br /><sub><b>PC Care, scanning.</b> Eleven checks, up to four at a time.</sub>
    </td>
  </tr>
</table>

<details>
<summary><b>More screenshots</b></summary>
<br />

<table>
  <tr>
    <td width="50%" valign="top">
      <a href="images/screenshot7.png"><img src="images/screenshot7.png" alt="PC Toolkit Pro Input Lock with its keyboard, mouse and shortcut settings" /></a>
      <br /><sub><b>Input Lock.</b> Blocks the keyboard and mouse while programs keep running.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="images/screenshot8.png"><img src="images/screenshot8.png" alt="PC Toolkit Pro Mouse Jiggler running with natural movement" /></a>
      <br /><sub><b>Mouse Jiggler.</b> Moves the pointer like a person would.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="images/screenshot1.png"><img src="images/screenshot1.png" alt="PC Toolkit Pro PC Care results with the recommended items selected" /></a>
      <br /><sub><b>PC Care, results.</b> Only safe items are selected for you.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="images/screenshot11.png"><img src="images/screenshot11.png" alt="PC Toolkit Pro startup manager listing programs, where they start from and how much they slow the start" /></a>
      <br /><sub><b>Startup manager.</b> What starts with Windows, and what slows it down.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="images/screenshot4.png"><img src="images/screenshot4.png" alt="PC Toolkit Pro Uninstaller listing the files, registry keys and shortcuts a program left behind" /></a>
      <br /><sub><b>Uninstaller.</b> What a program left behind, before anything is deleted.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="images/screenshot5.png"><img src="images/screenshot5.png" alt="PC Toolkit Pro Memory Cleaner with live RAM use, memory areas and automatic cleaning" /></a>
      <br /><sub><b>Memory Cleaner.</b> Choose what to clean and when.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="images/screenshot10.png"><img src="images/screenshot10.png" alt="PC Toolkit Pro Cleaner with the Windows drive drawn as blocks" /></a>
      <br /><sub><b>Cleaner.</b> How full the drive is, and quick cleaning.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="images/screenshot9.png"><img src="images/screenshot9.png" alt="PC Toolkit Pro search finding pages, settings and Windows tools" /></a>
      <br /><sub><b>Search.</b> Ctrl+K finds every page, setting and Windows tool.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="images/screenshot6.png"><img src="images/screenshot6.png" alt="PC Toolkit Pro System page with live processor, memory, disk and graphics use and Windows tools" /></a>
      <br /><sub><b>System.</b> Live use, and 36 Windows tools one click away.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="images/screenshot12.png"><img src="images/screenshot12.png" alt="PC Toolkit Pro Power page counting down to a scheduled shutdown" /></a>
      <br /><sub><b>Power.</b> A shutdown timer you can cancel.</sub>
    </td>
  </tr>
  <tr>
    <td width="50%" valign="top">
      <a href="images/screenshot13.png"><img src="images/screenshot13.png" alt="PC Toolkit Pro Information page with the hardware and Windows report" /></a>
      <br /><sub><b>Information.</b> The hardware report you can copy.</sub>
    </td>
    <td width="50%" valign="top">
      <a href="images/screenshot14.png"><img src="images/screenshot14.png" alt="PC Toolkit Pro Activity History grouped by day" /></a>
      <br /><sub><b>Activity History.</b> What was done, day by day.</sub>
    </td>
  </tr>
</table>

</details>

<sub>The screenshots show sample data.</sub>

---



## Features

| Page | What you get |
| --- | --- |
| **Cleaner** | Deletes temporary files, Prefetch and the Recycle Bin after you confirm, with progress and cancel. Runs Windows' own Disk Cleanup steps with one click and leaves your Downloads folder alone. Shows how full the Windows drive is. Works without administrator rights; files it may not touch are skipped. |
| **Deep Cleanup** | About 90 cleanup rules for Windows, apps, browsers and developer tools, plus project build output (`node_modules`, `target`, `bin`/`obj`, Unity, Unreal and more), Docker build cache, Conda, unused Rust toolchains and local AI models. Projects you changed in the last 7 days are never selected. Links, junctions and OneDrive placeholders are never followed. |
| **PC Care** | Eleven checks in one scan: privacy traces, junk, broken shortcuts, registry leftovers, startup programs, security settings, antivirus and firewall, Windows Update, outdated programs (winget), disk health and disk optimization. Only safe items are selected for you, and settings and registry fixes can be undone. |
| **Startup manager** | Registry entries, Startup folders, logon tasks, services and Store apps in one list. Turn them on or off the way Task Manager does, start them later, and see what slows down the start according to Windows' own boot log. |
| **Uninstaller** | Desktop programs and Store apps with their icons. Runs the program's own uninstaller, then lists the files, registry entries, shortcuts, services and tasks it left behind. Files go to the Recycle Bin and registry entries are saved to a `.reg` file first. Also notices programs that were removed by something else. |
| **Memory Cleaner** | Eight memory areas to choose from, live physical and virtual RAM, and automatic cleaning on a schedule (from every 5 minutes) or when free RAM runs low, also while the app sits in the tray. The RAM circle in the title bar cleans with one click. Uses Windows' own memory functions. |
| **System** | Live processor, memory, disk and NVIDIA graphics use, and 36 Windows tools one click away. |
| **Power** | Shut down, restart, sleep, hibernate, lock, sign out, and a shutdown timer with a live countdown you can cancel. |
| **Information** | A hardware report (processor, memory, graphics, disks, monitors, motherboard, Windows) you can copy to the clipboard. |
| **Search** | **Ctrl+K** finds every page, setting and Windows tool. It only opens things: whatever deletes, locks or shuts down still asks on its own page. |
| **Activity History** | What was cleaned, removed, locked or scheduled, grouped by day and stored only on your PC. Keeps the last 100 entries, or any number up to 1,000. |
| **Tray, startup and updates** | Runs from the system tray with live RAM use, **Clean memory** and power actions. Can start with Windows, start in the tray and always run as administrator. Light, dark or Windows theme. Updates are signed and never download until you say so. |

### Tools

| Tool | What you get |
| --- | --- |
| **Input Lock** | Blocks the keyboard, the mouse buttons and the wheel while downloads, videos and other programs keep running. The pointer can still move, or you can freeze it too. Lock and unlock with your own shortcut (Ctrl, Alt or Shift plus a key) or by typing a word you choose, from any program. |
| **Mouse Jiggler** | Keeps the PC from going idle with curved, human-like pointer moves. Set the distance, speed and pause between moves, add an occasional scroll, let it work only while you are away, and stop it after a set time. Works while Input Lock is on. |

Good to know:

- Input Lock is for children, pets and cleaning the keyboard. It does not replace signing out: Ctrl+Alt+Del and Win+L always work, and restarting the PC unlocks it.
- If you set a word, your typing is compared with it so it can lock the PC. Nothing you type is saved or sent, and you can turn this off.
- Mouse Jiggler's moves are marked as generated by Windows, so software that looks for that mark can tell.
- Both tools are off when the app starts. The history records how long they ran and how much was blocked or moved, never which keys were pressed.

**Keywords this project targets:** Windows cleaner, PC cleaner, PC care, app uninstaller, leftover cleaner, startup manager, node_modules cleaner, junk file cleaner, temp file cleaner, disk cleanup, RAM cleaner, memory cleaner, free RAM, memory optimizer, Windows optimizer, keyboard lock, mouse lock, input locker, mouse jiggler, keep PC awake, system utility, system tray cleaner, Tauri Windows app, Vue desktop app.

---



## Stack

- **Shell:** Tauri 2 (window starts hidden until Vue mounts — no startup hang)
- **UI:** Vue 3 + TypeScript + Pinia + Tailwind CSS 4
- **Backend:** `pctoolkit-core` (product logic, no Tauri) + `pctoolkit-platform` (Windows OS facts / Win32)
- **Updates:** `@tauri-apps/plugin-updater` + signed NSIS artifacts on GitHub Releases

---



## Download

1. Open **[Releases](https://github.com/SSujitX/pc-toolkit-pro/releases/latest)**
2. Run the **NSIS setup** (`PC Toolkit Pro vX.Y.Z Setup.exe`) — installs for the current user to `%LOCALAPPDATA%\PC Toolkit Pro\` (Start Menu + `uninstall.exe`, no admin required for install)
3. Optional: in **Settings → Startup**, turn on **Start with Windows**, **Start in the tray** and **Always run as administrator**. Full memory cleaning, some PC Care fixes and uninstalling for all users need administrator rights. Without them those items are skipped, and the app offers **Restart as administrator** when it matters.
4. Optional: close the window to keep the app in the tray. **Clean memory**, automatic cleaning and the power actions stay available there; **Exit** quits.

---



## Develop

```bash
pnpm install
pnpm tauri:dev
```

Needs **Rust stable** and **Windows C++ / MSVC** build tools.

UI-only preview (no Rust link):

```bash
pnpm dev
```

Retake the screenshots in this README with sample data (needs Chrome):

```bash
pnpm screenshots:readme
```

---



## Build

```bash
pnpm tauri:build
```

---



## License

[MIT](LICENSE) © PC Toolkit Pro / [SSujitX](https://github.com/SSujitX)

---

PC Toolkit Pro — Windows junk cleaner, RAM memory optimizer, uninstaller, system monitor, input lock and mouse jiggler. Built with Tauri, Vue, and Rust.

---



### **Get Help**

- 🐛 **Issues**: [GitHub Issues](https://github.com/SSujitX/pc-toolkit-pro/issues)
- 💬 **Discussions**: [GitHub Discussions](https://github.com/SSujitX/pc-toolkit-pro/discussions)



### **Stay Updated**

- ⭐ **Star** this repository for updates
- 👀 **Watch** for new releases
- 🔔 **Follow** for announcements

---

**Made with ❤️ for the Windows Community**

*PC Toolkit Pro - Empowering Windows Users Since 2025*

[⬆️ Back to Top](#pc-toolkit-pro)