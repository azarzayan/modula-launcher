<div align="center">

<img src="./logo.png" alt="Modula Launcher logo" width="84" height="84">

<h1>Modula Launcher</h1>

<p align="center">
  <a href="https://modulamc.in">Website</a>
  ·
  <a href="#building-from-source">Building from source</a>
  ·
  <a href="#download">Download</a>
  ·
  <a href="https://discord.gg/SJUaHNgYTF">Discord</a>
</p>

![Rust](https://img.shields.io/badge/Rust-stable-09090C?style=flat-square&logo=rust&logoColor=white)
![Freya](https://img.shields.io/badge/UI-Freya-09090C?style=flat-square)
![Windows](https://img.shields.io/badge/Windows-x64-09090C?style=flat-square&logo=windows&logoColor=white)
![Linux](https://img.shields.io/badge/Linux-x64-09090C?style=flat-square&logo=linux&logoColor=white)
![License](https://img.shields.io/badge/License-GPL--3.0--only-09090C?style=flat-square)

### A hardware-tuned Minecraft launcher built in Rust with Freya and SmartTune

Keep every modpack in its own cluster, tune Java and game settings in one click, diagnose crashes, and install signed updates — on Windows and Linux.
</div>

<div align="center">
  <table>
    <tr>
      <td colspan="2">
        <img alt="Modula Launcher home screen with God Rays backdrop" src="./.github/screenshots/home.png](https://i.postimg.cc/HLv9D91Q/image.png" />
      </td>
    </tr>
    <tr>
      <td width="68%">
        <img alt="Modula Launcher cluster and SmartTune preset view" src="./.github/screenshots/clusters.png" />
      </td>
      <td width="32%">
        <img alt="Modula Launcher update and changelog screen" src="./.github/screenshots/updates.png" />
      </td>
    </tr>
  </table>
</div>
<div align="center">
  <sub>
    2.0 brings live God Rays and Starfield backdrops, a Liquid Glass reveal splash, and custom version artwork.
  </sub>
</div>

> [!IMPORTANT]
> **Unofficial launcher notice.**
>
> Modula Launcher is an independent, third-party launcher and is not affiliated with Mojang Studios or Microsoft. You need your own Microsoft account that owns Minecraft: Java Edition; Modula does not bypass account checks or include piracy features.

## Features

- **SmartTune Engine (`modula_tune`)** — Probes system RAM and CPU cores/threads to pick safe heap bounds, Generational ZGC or Tuned G1GC flags, and `options.txt` presets (`Potato`, `PvP`, `SMP`, `Quality`) with atomic one-click rollback.
- **Clusters** — Dedicated and shared instances, so each modpack or setup has its own isolated game folder, with shared worlds and settings where you want them.
- **Mods & modpacks** — Browse and install from Modrinth and CurseForge, update or repair modpacks, and manage Java runtimes from inside the launcher.
- **Crash & telemetry diagnostics** — Reads cluster logs or pasted crash reports to pinpoint OOM errors, Java version mismatches, OpenGL/GLFW driver failures, and Mixin conflicts, with quick remediation actions.
- **Shares** — Send a cluster to a friend with a share code or link and keep it in sync.
- **Signed auto-updates** — Updates are signed, verified against a built-in public key, and installed straight from GitHub Releases.
- **Built-in CLI** — The `modula` command can inspect your setup, launch clusters, and check for updates, and talks to a running launcher over IPC.
- **English & Malayalam** — Native `മലയാളം` (`ml_IN`) translation with synced Noto Sans Malayalam UI typography.
- **Local-first data** — Settings, logs, and clusters stay on your machine (`%APPDATA%\Modula\ModulaLauncher`).

## Download

Grab the latest signed build from the [Releases page](https://github.com/azarzayan/modula-launcher/releases/latest).

| Platform | Package | Auto-update |
| --- | --- | --- |
| Windows 10/11 (x64) | `modula_app_<version>_x64-setup.exe` | Installs silently in place |
| Linux (x64) | `.AppImage` | Replaces itself in place |
| Linux (x64) | `.deb` | No
