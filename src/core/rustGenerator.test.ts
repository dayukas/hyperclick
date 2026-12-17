import test from 'node:test';
import assert from 'node:assert/strict';
import { generateRustCrate } from './rustGenerator';
import { DEFAULT_HYPERCLICK_CONFIG } from './types';

test('generateRustCrate emits P-Core MMCSS affinity, 64-INPUT batch, static CRT .cargo/config.toml, and clean 13-file crate', () => {
  const files = generateRustCrate({
    ...DEFAULT_HYPERCLICK_CONFIG,
    targetCps: 1250,
    dutyCyclePct: 40,
    clickType: 'double',
    positionMode: 'fixed',
    fixedX: 640,
    fixedY: 480,
    tweenMoveEnabled: true,
    tweenDurationMs: 110,
    cornerFailsafe: true,
    unlimitedAntiFreeze: true,
    clickLimitEnabled: true,
    clickLimitCount: 25000,
    timeLimitEnabled: true,
    timeLimitSecs: 90,
    intervalMode: false,
    intervalMs: 2500,
    startDelaySecs: 3,
    runOnStartup: true,
    selectedApps: ['Minecraft 1.21.4 - Multiplayer (javaw.exe)'],
  });

  assert.equal(files.length, 15);
  const paths = files.map((f) => f.path);
  assert.ok(paths.includes('.cargo/config.toml'));
  assert.ok(paths.includes('.github/workflows/release.yml'));
  assert.ok(paths.includes('Cargo.toml'));
  assert.ok(paths.includes('build.rs'));
  assert.ok(paths.includes('src/tray.rs'));
  assert.ok(paths.includes('src/timer.rs'));
  assert.ok(paths.includes('src/ui.rs'));
  assert.ok(paths.includes('src/hooks.rs'));
  assert.ok(paths.includes('src/injector.rs'));

  const buildRs = files.find((f) => f.path === 'build.rs')!.content;
  assert.ok(buildRs.includes('hyperclick_icon.o'));
  assert.ok(buildRs.includes('ICON_SIZES: [usize; 6] = [16, 32, 48, 64, 128, 256]'));
  assert.ok(buildRs.includes('VERSIONINFO'));
  assert.ok(buildRs.includes('build_rsrc_coff_object'));
  assert.ok(buildRs.includes('cargo:rustc-link-arg-bins='));

  const workflowYml = files.find((f) => f.path === '.github/workflows/release.yml')!.content;
  assert.ok(workflowYml.includes('working-directory: hyperclick'));
  assert.ok(workflowYml.includes('cargo build --release --target x86_64-pc-windows-msvc'));
  assert.ok(workflowYml.includes('hyperclick/dist/hyperclick.exe'));
  assert.ok(workflowYml.includes('softprops/action-gh-release@v2'));

  const cargoConfig = files.find((f) => f.path === '.cargo/config.toml')!.content;
  assert.ok(cargoConfig.includes('+crt-static'));
  assert.ok(cargoConfig.includes('x86_64-pc-windows-gnu'));
  assert.ok(cargoConfig.includes('link-self-contained=yes'));

  const cargo = files.find((f) => f.path === 'Cargo.toml')!.content;
  assert.ok(!cargo.includes('sentry'));
  assert.ok(cargo.includes('version = "0.8.4"'));
  assert.ok(
    cargo.includes(
      'self_update = { version = "0.42", features = ["archive-zip", "compression-zip-deflate"] }'
    )
  );
  assert.ok(!cargo.includes('"native-tls"'));
  assert.ok(cargo.includes('tray-icon = "0.19"'));
  assert.ok(cargo.includes('default-features = false'));
  assert.ok(cargo.includes('"glow"'));
  assert.ok(cargo.includes('Win32_System_Com'));
  assert.ok(cargo.includes('Win32_System_LibraryLoader'));
  assert.ok(cargo.includes('Win32_System_SystemInformation'));
  assert.ok(cargo.includes('Win32_UI_HiDpi'));
  assert.ok(cargo.includes('Win32_UI_Shell'));
  assert.ok(cargo.includes('Win32_Media'));
  assert.ok(cargo.includes('Win32_Security'));
  assert.ok(cargo.includes('Win32_System_Registry'));
  assert.ok(cargo.includes('lto = "fat"'));
  assert.ok(cargo.includes('strip = "symbols"'));

  const timerRs = files.find((f) => f.path === 'src/timer.rs')!.content;
  assert.ok(timerRs.includes('DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2'));
  assert.ok(timerRs.includes('ABOVE_NORMAL_PRIORITY_CLASS'));
  assert.ok(timerRs.includes('NORMAL_PRIORITY_CLASS'));
  assert.ok(timerRs.includes('PROCESS_POWER_THROTTLING_EXECUTION_SPEED'));
  assert.ok(timerRs.includes('apply_process_qos'));
  assert.ok(timerRs.includes('ActivePrecisionGuard'));
  assert.ok(timerRs.includes('NtSetTimerResolution'));
  assert.ok(timerRs.includes('NtDelayExecution'));
  assert.ok(timerRs.includes('THREAD_PRIORITY_HIGHEST'));
  assert.ok(timerRs.includes('THREAD_PRIORITY_NORMAL'));
  assert.ok(timerRs.includes('disable_thread_eco_qos(GetCurrentThread())'));
  assert.ok(timerRs.includes('GetLogicalProcessorInformationEx'));
  assert.ok(timerRs.includes('AvSetMmThreadCharacteristicsW'));
  assert.ok(timerRs.includes('LoadLibraryA'));
  assert.ok(timerRs.includes('GetProcAddress'));
  assert.ok(timerRs.includes('avrt.dll'));
  assert.ok(timerRs.includes('ntdll.dll'));
  assert.ok(!timerRs.includes('#[link(name = "avrt")]'));
  assert.ok(!timerRs.includes('PROCESS_POWER_THROTTLING_VERSION'));
  assert.ok(timerRs.includes('Version: 1'));
  assert.ok(timerRs.includes('SetThreadPriorityBoost'));
  assert.ok(timerRs.includes('SetThreadInformation'));
  assert.ok(timerRs.includes('SetThreadIdealProcessor'));
  assert.ok(timerRs.includes('SetThreadAffinityMask'));
  assert.ok(timerRs.includes('ideal_cpu > 0 && ideal_cpu < usize::BITS'));
  assert.ok(timerRs.includes('sleep_micros'));
  assert.ok(timerRs.includes('us < 2_000'));
  assert.ok(timerRs.includes('QueryPerformanceCounter'));
  assert.ok(timerRs.includes('QueryPerformanceFrequency'));
  assert.ok(timerRs.includes('timeBeginPeriod(1)'));
  assert.ok(timerRs.includes('CREATE_WAITABLE_TIMER_HIGH_RESOLUTION'));
  assert.ok(timerRs.includes('optimize_unlimited_thread'));
  assert.ok(timerRs.includes('yield_thread'));
  assert.ok(timerRs.includes('SwitchToThread'));
  assert.ok(timerRs.includes('AVRT_PRIORITY_NORMAL'));
  assert.ok(timerRs.includes('260'));

  const toml = files.find((f) => f.path === 'hyperclick.toml')!.content;
  assert.ok(toml.includes('esc_failsafe = false'));
  assert.ok(toml.includes('corner_failsafe = true'));
  assert.ok(toml.includes('time_limit_enabled = true'));
  assert.ok(toml.includes('time_limit_secs = 90'));
  assert.ok(toml.includes('interval_mode = false'));
  assert.ok(toml.includes('interval_ms = 2500'));
  assert.ok(toml.includes('start_delay_secs = 3'));
  assert.ok(toml.includes('tween_move_enabled = true'));
  assert.ok(toml.includes('tween_duration_ms = 110'));
  assert.ok(toml.includes('github_repo = ""'));
  assert.ok(toml.includes('auto_desktop_shortcut = true'));
  assert.ok(toml.includes('ui_theme = "frosted"'));

  const configRs = files.find((f) => f.path === 'src/config.rs')!.content;
  assert.ok(configRs.includes('pub struct AtomicEngineConfig'));
  assert.ok(configRs.includes('pub config_version: AtomicU64'));
  assert.ok(configRs.includes('pub fn vk_code'));
  assert.ok(configRs.includes('pub fn set_run_on_startup'));
  assert.ok(configRs.includes('Software\\\\Microsoft\\\\Windows\\\\CurrentVersion\\\\Run\\0'));
  assert.ok(configRs.includes('pub esc_failsafe: bool'));
  assert.ok(configRs.includes('pub time_limit_enabled: bool'));
  assert.ok(configRs.includes('pub time_limit_secs: u64'));
  assert.ok(configRs.includes('pub interval_mode: bool'));
  assert.ok(configRs.includes('pub interval_ms: u64'));
  assert.ok(configRs.includes('pub start_delay_secs: u64'));
  assert.ok(configRs.includes('pub tween_move_enabled: bool'));
  assert.ok(configRs.includes('pub tween_duration_ms: u64'));
  assert.ok(configRs.includes('pub fn compute_cycle_wait_us'));
  assert.ok(configRs.includes('"slow_5s"'));
  assert.ok(configRs.includes('pub github_repo: String'));
  assert.ok(configRs.includes('pub auto_check_updates: bool'));
  assert.ok(configRs.includes('auto_check_updates: true'));
  assert.ok(configRs.includes('pub fn parse_github_repo'));
  assert.ok(configRs.includes('pub fn resolve_crate_dir'));
  assert.ok(configRs.includes('pub fn find_git_repo_root'));
  assert.ok(configRs.includes('pub fn detect_source_dir'));
  assert.ok(configRs.includes('pub fn default_config_path'));
  assert.ok(configRs.includes('pub fn set_app_user_model_id'));
  assert.ok(configRs.includes('pub fn sync_windows_shortcuts'));
  assert.ok(configRs.includes('pub fn spawn_shortcut_sync'));
  assert.ok(configRs.includes('pub fn uninstall_windows_integration'));
  assert.ok(configRs.includes('EMBEDDED_ICO_BYTES'));
  assert.ok(configRs.includes('App Paths\\hyperclick.exe'));
  assert.ok(configRs.includes('HyperClick.lnk'));
  assert.ok(configRs.includes('SHGetFolderPathW'));
  assert.ok(configRs.includes('SHChangeNotify'));
  assert.ok(configRs.includes('IShellLinkW'));
  assert.ok(configRs.includes('IPersistFile'));
  assert.ok(configRs.includes('create_windows_lnk_native'));
  assert.ok(!configRs.includes('powershell.exe'));
  assert.ok(!configRs.includes('ie4uinit.exe'));
  assert.ok(configRs.includes('pub fn cleanup_old_update_binary'));
  assert.ok(configRs.includes('ClickType::Double'));
  assert.ok(configRs.includes('Triple = 3'));
  assert.ok(configRs.includes('Self::Hold'));
  assert.ok(configRs.includes('PositionMode::Fixed'));
  assert.ok(DEFAULT_HYPERCLICK_CONFIG.minimizeToTray === false);

  const tripleConfigRs = generateRustCrate({
    ...DEFAULT_HYPERCLICK_CONFIG,
    clickType: 'triple',
    escFailsafe: true,
    alwaysOnTop: true,
    soundFeedback: false,
    uiTheme: 'normal',
  }).find((f) => f.path === 'src/config.rs')!.content;
  assert.ok(tripleConfigRs.includes('ClickType::Triple'));
  assert.ok(tripleConfigRs.includes('esc_failsafe: true'));
  assert.ok(tripleConfigRs.includes('always_on_top: true'));
  assert.ok(tripleConfigRs.includes('ui_theme: UiTheme::Normal'));

  const engineRs = files.find((f) => f.path === 'src/engine.rs')!.content;
  assert.ok(engineRs.includes('Arc<AtomicEngineConfig>'));
  assert.ok(engineRs.includes('CacheAlignedU64'));
  assert.ok(engineRs.includes('reset_clicks'));
  assert.ok(engineRs.includes('.clamp(1, 256)'));
  assert.ok(engineRs.includes('send_us > 1_200'));
  assert.ok(engineRs.includes('16_000'));
  assert.ok(engineRs.includes('expected_cfg_ver'));
  assert.ok(engineRs.includes('adaptive_cap + 32'));
  assert.ok(engineRs.includes('now_cycle_qpc - last_safety_qpc'));
  assert.ok(engineRs.includes('telemetry.live_cps.0.store(0, Ordering::Relaxed)'));
  assert.ok(engineRs.includes('is_foreground_responsive'));
  assert.ok(engineRs.includes('is_cursor_over_own_window'));
  assert.ok(engineRs.includes('is_valid_window'));
  assert.ok(engineRs.includes('time_remaining_secs'));
  assert.ok(engineRs.includes('delay_remaining_ms'));
  assert.ok(engineRs.includes('interruptible_wait_until'));
  assert.ok(engineRs.includes('START_DELAY_ACTIVE'));
  assert.ok(engineRs.includes('tween_cursor_to'));
  assert.ok(engineRs.includes('sleep_micros'));
  assert.ok(engineRs.includes('yield_thread'));
  assert.ok(engineRs.includes('micro_residual'));
  assert.ok(engineRs.includes('BackgroundClickCache'));
  assert.ok(engineRs.includes('ActivePrecisionGuard'));
  assert.ok(engineRs.includes('can_micro_batch'));
  assert.ok(engineRs.includes('corner_failsafe.load(Ordering::Relaxed)'));
  assert.ok(engineRs.includes('ClickType::Hold'));
  assert.ok(engineRs.includes('ClickType::Triple => 3'));
  assert.ok(engineRs.includes('time_limit_enabled.load(Ordering::Relaxed)'));
  assert.ok(engineRs.includes('pause_reason'));
  assert.ok(engineRs.includes('set_unlimited_mode_active'));
  assert.ok(engineRs.includes('trigger_toggle_cue'));
  assert.ok(engineRs.includes('play_toggle_cue'));
  assert.ok(engineRs.includes('uipi_blocked'));
  assert.ok(engineRs.includes('PreparedBatch'));
  assert.ok(engineRs.includes('guard.send_raw_slice(slice)'));
  assert.ok(engineRs.includes('sample_lognormal_us'));
  assert.ok(engineRs.includes('sample_spatial_offset'));
  assert.ok(engineRs.includes('PositionMode::Sequence'));
  assert.ok(engineRs.includes('pub struct SpinLock'));
  assert.ok(engineRs.includes('spawn_unlimited_worker'));
  assert.ok(!engineRs.includes('chunks(128)'));
  assert.ok(engineRs.includes('bg_adaptive_cap'));
  assert.ok(engineRs.includes('config_version'));
  assert.ok(engineRs.includes('hyperclick-unlimited-spin'));
  assert.ok(engineRs.includes('wake_workers'));
  assert.ok(engineRs.includes('std::thread::park()'));
  assert.ok(engineRs.includes('0.004'));
  assert.ok(engineRs.includes('optimize_unlimited_thread'));
  assert.ok(!engineRs.includes('Mutex<HyperClickConfig>'));

  const hooksRs = files.find((f) => f.path === 'src/hooks.rs')!.content;
  assert.ok(hooksRs.includes('CachePaddedBool'));
  assert.ok(hooksRs.includes('CLICKER_ACTIVE'));
  assert.ok(hooksRs.includes('optimize_hook_thread'));
  assert.ok(hooksRs.includes('HINSTANCE::default()'));
  assert.ok(hooksRs.includes('GetAsyncKeyState'));
  assert.ok(hooksRs.includes('hyperclick-async-poll'));
  assert.ok(hooksRs.includes('-20_000'));
  assert.ok(hooksRs.includes('-80_000'));
  assert.ok(hooksRs.includes('-200_000'));
  assert.ok(hooksRs.includes('need_keyboard_hook'));
  assert.ok(hooksRs.includes('need_mouse_hook'));
  assert.ok(hooksRs.includes('same_mouse_trigger'));
  assert.ok(hooksRs.includes('set_unlimited_mode_active'));
  assert.ok(hooksRs.includes('cancel_hotkey_capture'));
  assert.ok(hooksRs.includes('schedule_ui_repaint'));
  assert.ok(hooksRs.includes('ASYNC_WAKE_EVENT'));
  assert.ok(hooksRs.includes('WaitForMultipleObjects'));
  assert.ok(hooksRs.includes('s.key_is_down.0.store(true, Ordering::Release)'));
  assert.ok(hooksRs.includes('is_picking_coord'));
  assert.ok(hooksRs.includes('WM_APP_SYNC_HOOKS'));
  assert.ok(hooksRs.includes('pub fn shutdown_hooks'));
  assert.ok(hooksRs.includes('WM_QUIT'));
  assert.ok(hooksRs.includes('0x1B'));
  assert.ok(hooksRs.includes('s.esc_failsafe.load(Ordering::Acquire)'));
  assert.ok(hooksRs.includes('begin_coord_pick'));
  assert.ok(hooksRs.includes('register_ui_context'));

  const trayRs = files.find((f) => f.path === 'src/tray.rs')!.content;
  assert.ok(trayRs.includes('pub fn build_app_icon_rgba'));
  assert.ok(trayRs.includes('apply_native_window_icon'));
  assert.ok(trayRs.includes('WM_SETICON'));
  assert.ok(trayRs.includes('Start / Stop Clicking'));
  assert.ok(trayRs.includes('sync_own_window_bounds'));
  assert.ok(trayRs.includes('shutdown_hooks()'));
  assert.ok(trayRs.includes('restore_main_window'));
  assert.ok(trayRs.includes('hide_main_window'));
  assert.ok(trayRs.includes('SW_HIDE'));
  assert.ok(trayRs.includes('SW_RESTORE'));
  assert.ok(trayRs.includes('SetForegroundWindow'));
  assert.ok(trayRs.includes('ViewportCommand::Close'));
  assert.ok(trayRs.includes('std::process::exit(0)'));
  assert.ok(trayRs.includes('sync_status'));
  assert.ok(trayRs.includes('Duration::from_secs(5)'));
  assert.ok(trayRs.includes('set_icon'));

  const mainRs = files.find((f) => f.path === 'src/main.rs')!.content;
  assert.ok(mainRs.includes('cleanup_old_update_binary()'));
  assert.ok(mainRs.includes('default_config_path()'));
  assert.ok(mainRs.includes('set_app_user_model_id()'));
  assert.ok(mainRs.includes('--uninstall'));
  assert.ok(mainRs.includes('spawn_shortcut_sync(config.auto_desktop_shortcut, false)'));
  assert.ok(mainRs.includes('build_app_icon_rgba(64'));
  assert.ok(mainRs.includes('.with_icon('));
  assert.ok(mainRs.includes('vsync: false'));
  assert.ok(mainRs.includes('config.esc_failsafe'));
  assert.ok(mainRs.includes('config.button.vk_code()'));
  assert.ok(mainRs.includes('548.0_f32, 772.0_f32'));

  const uiRs = files.find((f) => f.path === 'src/ui.rs')!.content;
  assert.ok(uiRs.includes('mouse_contour_template'));
  assert.ok(uiRs.includes('style.animation_time = 0.08_f32'));
  assert.ok(uiRs.includes('Color32::from_rgb(9, 9, 11)'));
  assert.ok(uiRs.includes('configure_native_fonts'));
  assert.ok(uiRs.includes('draw_brand_logo'));
  assert.ok(uiRs.includes('AUTO_RECHECK_INTERVAL'));
  assert.ok(uiRs.includes('Auto-recheck every 15m'));
  assert.ok(uiRs.includes('ScrollArea::vertical()'));
  assert.ok(uiRs.includes('ui.set_min_width(ui.available_width())'));
  assert.ok(uiRs.includes('fn draw_interactive_mouse(ui: &mut egui::Ui'));
  assert.ok(uiRs.includes('Self::draw_interactive_mouse(ui, &mut self.config.button)'));
  assert.ok(uiRs.includes('Stroke::new(1.0_f32'));
  assert.ok(uiRs.includes('Stroke::new(1.2_f32'));
  assert.ok(uiRs.includes('Choose Apps'));
  assert.ok(uiRs.includes('0..=100'));
  assert.ok(uiRs.includes('Button hold %'));
  assert.ok(uiRs.includes('Randomize'));
  assert.ok(uiRs.includes('reset_clicks'));
  assert.ok(uiRs.includes('Stop on Esc'));
  assert.ok(uiRs.includes('Top-left failsafe'));
  assert.ok(uiRs.includes('Minimize to tray on close'));
  assert.ok(uiRs.includes('Desktop shortcut'));
  assert.ok(uiRs.includes('Refresh Shortcut'));
  assert.ok(uiRs.includes('sync_windows_shortcuts'));
  assert.ok(uiRs.includes('spawn_shortcut_sync'));
  assert.ok(uiRs.includes('default_config_path()'));
  assert.ok(uiRs.includes('fn trigger_clean_exit'));
  assert.ok(uiRs.includes('self._tray = None;'));
  assert.ok(uiRs.includes('Updates (GitHub / Local)'));
  assert.ok(uiRs.includes('Check for Updates'));
  assert.ok(uiRs.includes('Git Pull & Rebuild'));
  assert.ok(uiRs.includes('resolve_crate_dir(&input_dir)'));
  assert.ok(uiRs.includes('find_git_repo_root(&crate_dir)'));
  assert.ok(uiRs.includes('hint_text(r"C:\\path\\to\\hyperclick")'));
  assert.ok(uiRs.includes('.bin_name("hyperclick.exe")'));
  assert.ok(uiRs.includes('self_update::backends::github::Update::configure()'));
  assert.ok(uiRs.includes('.password(true)'));
  assert.ok(uiRs.includes('Reload TOML'));
  assert.ok(uiRs.includes('ViewportCommand::CancelClose'));
  assert.ok(uiRs.includes('hide_main_window'));
  assert.ok(uiRs.includes('WindowLevel::AlwaysOnTop'));
  assert.ok(uiRs.includes('from_secs(30)'));
  assert.ok(uiRs.includes('register_ui_context'));
  assert.ok(uiRs.includes('Pick Spot'));
  assert.ok(uiRs.includes('is_picking_coord()'));
  assert.ok(uiRs.includes('ComboBox::from_id_salt("preset_combo")'));
  assert.ok(uiRs.includes('self.config.apply_preset(key)'));
  assert.ok(uiRs.includes('flush_pending_save'));
  assert.ok(uiRs.includes('last_hook_sig'));
  assert.ok(uiRs.includes('"Triple"'));
  assert.ok(uiRs.includes('"Every"'));
  assert.ok(uiRs.includes('"AFK Every 5s"'));
  assert.ok(uiRs.includes('"Time limit"'));
  assert.ok(uiRs.includes('"Delay:"'));
  assert.ok(uiRs.includes('"Smooth glide"'));
  assert.ok(uiRs.includes('cancel_hotkey_capture'));
  assert.ok(uiRs.includes('surrender_focus'));
  assert.ok(uiRs.includes('Over app (paused)'));
  assert.ok(uiRs.includes('uipi_blocked'));
  assert.ok(uiRs.includes('START'));
  assert.ok(uiRs.includes('draw_frosted_backdrop'));
  assert.ok(uiRs.includes('paint_soft_radial_ellipse'));
  assert.ok(uiRs.includes('build_rounded_glass_mesh'));
  assert.ok(uiRs.includes('Shape::Noop'));
  assert.ok(uiRs.includes('Color32::from_rgba_premultiplied'));
  assert.ok(uiRs.includes('egui::LayerId::background()'));
  assert.ok(uiRs.includes('egui::Layout::left_to_right(egui::Align::Center)'));
  assert.ok(uiRs.includes('draw_studio_card'));
  assert.ok(uiRs.includes('"Frosted"'));
  assert.ok(uiRs.includes('"Normal"'));
  assert.ok(uiRs.includes('1..=50000'));
  assert.ok(uiRs.includes('.clamp(1, 256)'));
  assert.ok(uiRs.includes('10_000'));
  assert.ok(uiRs.includes('10_000.0_f64.ln()'));
  assert.ok(uiRs.includes('anchor(Align2::CENTER_CENTER, Vec2::ZERO)'));
  assert.ok(uiRs.includes('.constrain(true)'));
  assert.ok(uiRs.includes('ui.set_max_width(436.0_f32)'));
  assert.ok(uiRs.includes('CursorIcon::PointingHand'));
  assert.ok(uiRs.includes('600'));

  const injectorRs = files.find((f) => f.path === 'src/injector.rs')!.content;
  assert.ok(injectorRs.includes('send_atomic_batch'));
  assert.ok(injectorRs.includes('send_prepared_batch'));
  assert.ok(injectorRs.includes('send_raw_slice'));
  assert.ok(injectorRs.includes('move_cursor_abs'));
  assert.ok(injectorRs.includes('VirtualScreenMetrics'));
  assert.ok(injectorRs.includes('Box::new([down; 512])'));
  assert.ok(injectorRs.includes('post_background_click_cached'));
  assert.ok(injectorRs.includes('queue_full'));
  assert.ok(injectorRs.includes('PostMessageW(target_hwnd, down_msg'));
  assert.ok(!injectorRs.includes('SendMessageTimeoutW'));
  assert.ok(injectorRs.includes('WM_XBUTTONDOWN_MSG'));
  assert.ok(injectorRs.includes('RealChildWindowFromPoint'));
  assert.ok(injectorRs.includes('ScreenToClient'));
  assert.ok(injectorRs.includes('MOUSEEVENTF_MOVE_NOCOALESCE'));
  assert.ok(injectorRs.includes('MOUSEEVENTF_VIRTUALDESK'));
  assert.ok(injectorRs.includes('#[link(name = "user32")]'));
  assert.ok(injectorRs.includes('MessageBeep(MB_OK.0)'));
  assert.ok(!injectorRs.includes('GetSystemMetrics, MessageBeep'));
  assert.ok(injectorRs.includes('impl Drop for ButtonGuard'));

  const filterRs = files.find((f) => f.path === 'src/window_filter.rs')!.content;
  assert.ok(filterRs.includes('QueryFullProcessImageNameW'));
  assert.ok(filterRs.includes('IsHungAppWindow'));
  assert.ok(filterRs.includes('SendMessageTimeoutW'));
  assert.ok(filterRs.includes('SMTO_ABORTIFHUNG'));
  assert.ok(filterRs.includes('GUI_INMOVESIZE'));
  assert.ok(filterRs.includes('is_foreground_responsive'));
  assert.ok(filterRs.includes('is_cursor_over_own_window'));
  assert.ok(filterRs.includes('update_own_window_rect'));
  assert.ok(filterRs.includes('is_valid_window'));
});
