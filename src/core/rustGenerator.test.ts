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
    cornerFailsafe: true,
    unlimitedAntiFreeze: true,
    clickLimitEnabled: true,
    clickLimitCount: 25000,
    runOnStartup: true,
    selectedApps: ['Minecraft 1.21.4 - Multiplayer (javaw.exe)'],
  });

  assert.equal(files.length, 14);
  const paths = files.map((f) => f.path);
  assert.ok(paths.includes('.cargo/config.toml'));
  assert.ok(paths.includes('.github/workflows/release.yml'));
  assert.ok(paths.includes('Cargo.toml'));
  assert.ok(paths.includes('src/tray.rs'));
  assert.ok(paths.includes('src/timer.rs'));
  assert.ok(paths.includes('src/ui.rs'));
  assert.ok(paths.includes('src/hooks.rs'));
  assert.ok(paths.includes('src/injector.rs'));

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
  assert.ok(cargo.includes('version = "0.8.2"'));
  assert.ok(
    cargo.includes(
      'self_update = { version = "0.42", features = ["archive-zip", "compression-zip-deflate"] }'
    )
  );
  assert.ok(!cargo.includes('"native-tls"'));
  assert.ok(cargo.includes('tray-icon = "0.19"'));
  assert.ok(cargo.includes('default-features = false'));
  assert.ok(cargo.includes('"glow"'));
  assert.ok(cargo.includes('Win32_System_LibraryLoader'));
  assert.ok(cargo.includes('Win32_System_SystemInformation'));
  assert.ok(cargo.includes('Win32_UI_HiDpi'));
  assert.ok(cargo.includes('Win32_Media'));
  assert.ok(cargo.includes('Win32_Security'));
  assert.ok(cargo.includes('Win32_System_Registry'));
  assert.ok(cargo.includes('lto = "fat"'));
  assert.ok(cargo.includes('strip = "symbols"'));

  const timerRs = files.find((f) => f.path === 'src/timer.rs')!.content;
  assert.ok(timerRs.includes('DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2'));
  assert.ok(timerRs.includes('SetPriorityClass'));
  assert.ok(timerRs.includes('SetProcessWorkingSetSize'));
  assert.ok(timerRs.includes('NtSetTimerResolution'));
  assert.ok(timerRs.includes('NtDelayExecution'));
  assert.ok(timerRs.includes('THREAD_PRIORITY_TIME_CRITICAL'));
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
  assert.ok(timerRs.includes('SetThreadAffinityMask'));
  assert.ok(timerRs.includes('QueryPerformanceCounter'));
  assert.ok(timerRs.includes('QueryPerformanceFrequency'));
  assert.ok(timerRs.includes('timeBeginPeriod(1)'));
  assert.ok(timerRs.includes('CREATE_WAITABLE_TIMER_HIGH_RESOLUTION'));
  assert.ok(timerRs.includes('optimize_unlimited_thread'));
  assert.ok(timerRs.includes('AVRT_PRIORITY_CRITICAL'));

  const toml = files.find((f) => f.path === 'hyperclick.toml')!.content;
  assert.ok(toml.includes('esc_failsafe = false'));
  assert.ok(toml.includes('corner_failsafe = true'));
  assert.ok(toml.includes('github_repo = ""'));

  const configRs = files.find((f) => f.path === 'src/config.rs')!.content;
  assert.ok(configRs.includes('pub struct AtomicEngineConfig'));
  assert.ok(configRs.includes('pub fn vk_code'));
  assert.ok(configRs.includes('pub fn set_run_on_startup'));
  assert.ok(configRs.includes('Software\\\\Microsoft\\\\Windows\\\\CurrentVersion\\\\Run\\0'));
  assert.ok(configRs.includes('pub esc_failsafe: bool'));
  assert.ok(configRs.includes('pub github_repo: String'));
  assert.ok(configRs.includes('pub fn parse_github_repo'));
  assert.ok(configRs.includes('pub fn resolve_crate_dir'));
  assert.ok(configRs.includes('pub fn find_git_repo_root'));
  assert.ok(configRs.includes('pub fn detect_source_dir'));
  assert.ok(configRs.includes('pub fn cleanup_old_update_binary'));
  assert.ok(configRs.includes('ClickType::Double'));
  assert.ok(configRs.includes('Self::Hold'));
  assert.ok(configRs.includes('PositionMode::Fixed'));
  assert.ok(DEFAULT_HYPERCLICK_CONFIG.minimizeToTray === false);

  const holdConfigRs = generateRustCrate({
    ...DEFAULT_HYPERCLICK_CONFIG,
    clickType: 'hold',
    escFailsafe: true,
    alwaysOnTop: true,
    soundFeedback: false,
  }).find((f) => f.path === 'src/config.rs')!.content;
  assert.ok(holdConfigRs.includes('ClickType::Hold'));
  assert.ok(holdConfigRs.includes('esc_failsafe: true'));
  assert.ok(holdConfigRs.includes('always_on_top: true'));

  const engineRs = files.find((f) => f.path === 'src/engine.rs')!.content;
  assert.ok(engineRs.includes('Arc<AtomicEngineConfig>'));
  assert.ok(engineRs.includes('CacheAlignedU64'));
  assert.ok(engineRs.includes('reset_clicks'));
  assert.ok(engineRs.includes('.clamp(1, 128)'));
  assert.ok(!engineRs.includes('is_foreground_responsive'));
  assert.ok(engineRs.includes('corner_failsafe.load(Ordering::Relaxed)'));
  assert.ok(engineRs.includes('ClickType::Hold'));
  assert.ok(engineRs.includes('play_toggle_cue'));
  assert.ok(engineRs.includes('uipi_blocked'));
  assert.ok(engineRs.includes('PreparedBatch'));
  assert.ok(engineRs.includes('send_raw_slice'));
  assert.ok(engineRs.includes('sample_lognormal_us'));
  assert.ok(engineRs.includes('sample_spatial_offset'));
  assert.ok(engineRs.includes('PositionMode::Sequence'));
  assert.ok(engineRs.includes('pub struct SpinLock'));
  assert.ok(engineRs.includes('spawn_unlimited_worker'));
  assert.ok(engineRs.includes('hyperclick-unlimited-spin'));
  assert.ok(engineRs.includes('wake_unlimited_worker'));
  assert.ok(engineRs.includes('optimize_unlimited_thread'));
  assert.ok(!engineRs.includes('Mutex<HyperClickConfig>'));

  const hooksRs = files.find((f) => f.path === 'src/hooks.rs')!.content;
  assert.ok(hooksRs.includes('CachePaddedBool'));
  assert.ok(hooksRs.includes('optimize_hook_thread'));
  assert.ok(hooksRs.includes('HINSTANCE::default()'));
  assert.ok(hooksRs.includes('GetAsyncKeyState'));
  assert.ok(hooksRs.includes('hyperclick-async-poll'));
  assert.ok(hooksRs.includes('need_mouse_hook'));
  assert.ok(hooksRs.includes('same_mouse_trigger'));
  assert.ok(hooksRs.includes('WM_APP_SYNC_HOOKS'));
  assert.ok(hooksRs.includes('pub fn shutdown_hooks'));
  assert.ok(hooksRs.includes('WM_QUIT'));
  assert.ok(hooksRs.includes('0x1B'));
  assert.ok(hooksRs.includes('s.esc_failsafe.load(Ordering::Acquire)'));
  assert.ok(hooksRs.includes('begin_coord_pick'));

  const trayRs = files.find((f) => f.path === 'src/tray.rs')!.content;
  assert.ok(trayRs.includes('shutdown_hooks()'));
  assert.ok(trayRs.includes('restore_main_window'));
  assert.ok(trayRs.includes('hide_main_window'));
  assert.ok(trayRs.includes('SW_HIDE'));
  assert.ok(trayRs.includes('SW_RESTORE'));
  assert.ok(trayRs.includes('SetForegroundWindow'));
  assert.ok(trayRs.includes('ViewportCommand::Close'));
  assert.ok(trayRs.includes('std::process::exit(0)'));
  assert.ok(trayRs.includes('sync_status'));
  assert.ok(trayRs.includes('set_icon'));

  const mainRs = files.find((f) => f.path === 'src/main.rs')!.content;
  assert.ok(mainRs.includes('cleanup_old_update_binary()'));
  assert.ok(mainRs.includes('config.esc_failsafe'));
  assert.ok(mainRs.includes('config.button.vk_code()'));
  assert.ok(mainRs.includes('520.0_f32, 680.0_f32'));

  const uiRs = files.find((f) => f.path === 'src/ui.rs')!.content;
  assert.ok(uiRs.includes('Color32::from_rgb(9, 9, 11)'));
  assert.ok(uiRs.includes('ScrollArea::vertical()'));
  assert.ok(uiRs.includes('ui.set_min_width(ui.available_width())'));
  assert.ok(uiRs.includes('fn draw_interactive_mouse(ui: &mut egui::Ui'));
  assert.ok(uiRs.includes('Self::draw_interactive_mouse(ui, &mut self.config.button)'));
  assert.ok(uiRs.includes('Stroke::new(1.0_f32'));
  assert.ok(uiRs.includes('Stroke::new(1.2_f32'));
  assert.ok(uiRs.includes('Choose Apps'));
  assert.ok(uiRs.includes('0..=100'));
  assert.ok(uiRs.includes('Button hold %'));
  assert.ok(uiRs.includes('Human-like'));
  assert.ok(uiRs.includes('reset_clicks'));
  assert.ok(uiRs.includes('Esc stops'));
  assert.ok(uiRs.includes('Corner stop (0,0)'));
  assert.ok(uiRs.includes('Close (X) hides to tray'));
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
  assert.ok(uiRs.includes('from_millis(400)'));
  assert.ok(uiRs.includes('Pick Spot'));
  assert.ok(uiRs.includes('uipi_blocked'));
  assert.ok(uiRs.includes('START'));

  const injectorRs = files.find((f) => f.path === 'src/injector.rs')!.content;
  assert.ok(injectorRs.includes('send_atomic_batch'));
  assert.ok(injectorRs.includes('send_prepared_batch'));
  assert.ok(injectorRs.includes('send_raw_slice'));
  assert.ok(injectorRs.includes('VirtualScreenMetrics'));
  assert.ok(injectorRs.includes('[down; 256]'));
  assert.ok(!injectorRs.includes('SendMessageTimeoutW'));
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
});
