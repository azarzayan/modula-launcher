# Modula Launcher

Hardware-tuned Minecraft launcher built in Rust with Freya and SmartTune.

## Highlights

- **SmartTune Engine (`modula_tune`)**: Automatically probes system RAM and CPU cores/threads to choose safe heap bounds, Generational ZGC or Tuned G1GC flags, and `options.txt` presets (`Potato`, `PvP`, `SMP`, `Quality`) with atomic 1-click rollback.
- **Crash & Telemetry Diagnostics**: Reads cluster logs or pasted crash reports to pinpoint OOM errors, Java version mismatches, OpenGL/GLFW driver failures, and Mixin conflicts with quick remediation actions.
- **Full Instance & Mod Management**: Dedicated and shared instances, Modrinth/CurseForge browsing, Java runtime management, and local-first isolated data storage (`%APPDATA%\Modula\ModulaLauncher`).

## Build & Run

```powershell
cargo run -p modula_app
```

## License

Licensed under the **GNU General Public License v3.0 (GPL-3.0-only)** — see [LICENSE](./LICENSE).
