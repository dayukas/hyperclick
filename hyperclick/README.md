# HyperClick — Ultra-Fast, Simple Pure-Rust Auto-Clicker

Zero bloat, zero telemetry, standalone Windows binary, lock-free cache-padded atomic threads, P-Core hybrid CPU pinning + MMCSS `"Games"` boost, `NtSetTimerResolution` (0.5 ms) + hardware QPC spin-tail timing, Per-Monitor v2 DPI awareness, and a lightweight `eframe` (`glow`, no AccessKit polling) + `tray-icon` GUI.

## Engineered From Windows Internals
- **Fastest Scheduling & Timing**: Dynamic `ABOVE_NORMAL_PRIORITY_CLASS` + `NORMAL_PRIORITY_CLASS` idle QoS, `ActivePrecisionGuard` (`NtSetTimerResolution(5000)` + `NtDelayExecution`), `SetThreadPriorityBoost(true)`, EcoQoS opt-out, `GetLogicalProcessorInformationEx` P-Core affinity (`SetThreadAffinityMask`), and dynamic `avrt.dll` MMCSS `"Games"`.
- **Reliable Global Hotkeys**: Dynamic idle-only `WH_MOUSE_LL` + `WH_KEYBOARD_LL` hooks (auto-unhooked during high-CPS bursts) paired with `TIME_CRITICAL` `GetAsyncKeyState` polling, `ASYNC_WAKE_EVENT` wakeup, and self-injection filtering (`dwExtraInfo` + `LLMHF_INJECTED`).
- **Simple Controls**: 1-click hotkey capture (`Esc` to cancel), `Hold` / `Toggle`, `Single` / `Double` / `Triple` / `Hold`, `0%–100%` duty cycle (`0%` = single atomic `SendInput` pair), dedicated spin-burst Unlimited Mode (`1–256` batch), `Cursor` / `Fixed X,Y` / `Multi` waypoints, `Frosted` / `Normal` themes, `Choose Apps`, and 0%-CPU tray hiding.

## Build on Windows (w64devkit + Rust GNU)
```powershell
cd C:\Users\fykem\Desktop\hyperclick-repo
git pull
cd hyperclick
$env:Path = "C:\w64devkit\bin;C:\Program Files\Rust stable GNU 1.100\bin;$env:Path"
$env:RUSTFLAGS = "-C link-self-contained=yes"
cargo build --release
.\target\release\hyperclick.exe
```

## Zero-ZIP Updates (Git Pull or GitHub Releases)
1. **Git Repo (`git pull` + rebuild)**: Click **Updates → Git Pull & Rebuild** inside HyperClick (finds parent git repo root for `git pull --ff-only`, prepends `w64devkit` + Rust GNU if installed, and runs `cargo build --release` inside `hyperclick/`).
2. **GitHub Releases (`self_update`)**: Push a version tag (`git tag v0.8.4 && git push --tags`). The root `.github/workflows/release.yml` builds `hyperclick.exe` automatically; users click **Updates → Check for Updates** (on-demand only, zero background network traffic).
