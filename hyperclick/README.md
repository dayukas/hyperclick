# HyperClick — Ultra-Fast, Simple Pure-Rust Auto-Clicker

Zero bloat, zero telemetry, standalone Windows binary, lock-free cache-padded atomic threads, P-Core hybrid CPU pinning + MMCSS `"Games"` boost, hardware QPC + `CreateWaitableTimerExW` timing, Per-Monitor v2 DPI awareness, and a lightweight `eframe` (`glow`, no AccessKit polling) + `tray-icon` GUI.

## Engineered From Windows Internals
- **Fastest Scheduling & Timing**: `HIGH_PRIORITY_CLASS`, `SetThreadPriorityBoost(true)`, EcoQoS opt-out (`ThreadPowerThrottling` & `PROCESS_POWER_THROTTLING_IGNORE_TIMER_RESOLUTION`), `GetLogicalProcessorInformationEx` P-Core affinity, dynamic `avrt.dll` MMCSS `"Games"`, and `QueryPerformanceCounter` spin-tail (`WaitableTimer` only > 1.25 ms).
- **Zero-Hook, Zero-Lag Input**: Dynamically unhooks `WH_MOUSE_LL` whenever a keyboard hotkey is active so `SendInput` runs with zero mouse-hook IPC overhead, stack `[INPUT; 64]` batching, `SwitchToThread` anti-freeze backpressure, `RealChildWindowFromPoint` + `ScreenToClient` for `PostMessageW`, and UIPI elevation detection.
- **Simple Controls**: 1-click hotkey capture, `Hold` / `Toggle`, `Single` / `Double` / `Hold Down`, `Cursor` / `Fixed X,Y` with global `Pick X/Y`, `Always on Top`, `Sound Cue`, optional `Esc` & `(0,0)` Corner Fail-Safes, `Choose Apps`, and 0%-CPU tray hiding (including on window `X`).

## Build on Windows (64-bit MSVC or GNU / w64devkit)
```powershell
cd hyperclick
cargo build --release
.\target\release\hyperclick.exe
```

## Zero-ZIP Updates (Git Pull or GitHub Releases)
1. **Git Repo (`git pull` + rebuild)**: Click **Updates → Git Pull & Rebuild** inside HyperClick (automatically finds the parent git repo root for `git pull --ff-only` and runs `cargo build --release` inside `hyperclick/`).
2. **GitHub Releases (`self_update`)**: Push a version tag (`git tag v0.8.2 && git push --tags`). The root `.github/workflows/release.yml` builds `hyperclick.exe` automatically; users click **Updates → Check for Updates** (on-demand only, zero background network traffic).
