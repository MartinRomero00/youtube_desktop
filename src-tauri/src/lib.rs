use std::sync::Mutex;

use arboard::Clipboard;
use tauri::{
    menu::{Menu, MenuBuilder, MenuItem, PredefinedMenuItem, SubmenuBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    webview::PageLoadEvent,
    AppHandle, Manager, PhysicalPosition, PhysicalSize, Position, Size, WebviewUrl,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};
use url::Url;

const MENU_SHOW_HIDE: &str = "show_hide";
const MENU_MODE_MUSIC: &str = "mode_music";
const MENU_MODE_YOUTUBE: &str = "mode_youtube";
const MENU_TOGGLE_PIP: &str = "toggle_pip";
const MENU_TOGGLE_FULLSCREEN: &str = "toggle_fullscreen";
const MENU_RESET_ZOOM: &str = "reset_zoom";
const MENU_OPEN_CLIPBOARD: &str = "open_clipboard";
const MENU_FREE_RAM: &str = "free_ram";
const MENU_HIDE_TO_TRAY: &str = "hide_to_tray";
const MENU_QUIT: &str = "quit";

const DEFAULT_WIDTH: f64 = 1280.0;
const DEFAULT_HEIGHT: f64 = 800.0;
const DEFAULT_ZOOM: f64 = 0.9;
const PIP_WIDTH: f64 = 480.0;
const PIP_HEIGHT: f64 = 270.0;
const PIP_MARGIN_LOGICAL: f64 = 16.0;

const PAGE_ENHANCER_SCRIPT: &str = r#"
(() => {
  const host = window.location.hostname;

  if (host === 'music.youtube.com') {
    const PERF_STYLE_ID = 'yt-desktop-music-perf-style';

    function injectPerfStyles() {
      if (document.getElementById(PERF_STYLE_ID)) return;
      const style = document.createElement('style');
      style.id = PERF_STYLE_ID;
      style.textContent = `
        ytmusic-player-queue-item,
        ytmusic-responsive-list-item-renderer {
          content-visibility: auto;
          contain-intrinsic-size: auto 56px;
        }
        ytmusic-two-row-item-renderer {
          content-visibility: auto;
          contain-intrinsic-size: auto 240px;
        }
      `;
      (document.head || document.documentElement).appendChild(style);
    }

    if (document.readyState === 'loading') {
      document.addEventListener('DOMContentLoaded', injectPerfStyles, { once: true });
    } else {
      injectPerfStyles();
    }
    return;
  }

  if (host === 'www.youtube.com' || host === 'youtube.com' || host === 'm.youtube.com') {
    const HUD_ID = 'yt-desktop-volume-hud';
    const HUD_STYLE_ID = 'yt-desktop-volume-style';
    let hudTimer = null;
    let wheelAccum = 0;
    let lastWheelAt = 0;

    function ensureHudStyles() {
      if (document.getElementById(HUD_STYLE_ID)) return;
      const style = document.createElement('style');
      style.id = HUD_STYLE_ID;
      style.textContent = `
        #${HUD_ID} {
          position: absolute;
          top: 16px;
          left: 50%;
          transform: translateX(-50%);
          z-index: 2147483647;
          pointer-events: none;
          background: rgba(15, 15, 15, 0.82);
          color: #ffffff;
          font-family: Roboto, Arial, sans-serif;
          font-size: 14px;
          font-weight: 500;
          padding: 6px 14px;
          border-radius: 18px;
          border: 1px solid rgba(255, 255, 255, 0.14);
          opacity: 0;
          transition: opacity 0.14s ease;
        }
        #${HUD_ID}[data-visible="true"] {
          opacity: 1;
        }
      `;
      (document.head || document.documentElement).appendChild(style);
    }

    function showVolumeHud(player, volume) {
      ensureHudStyles();
      let hud = player.querySelector(`#${HUD_ID}`);
      if (!hud) {
        hud = document.createElement('div');
        hud.id = HUD_ID;
        player.appendChild(hud);
      }
      hud.textContent = volume === 0 ? 'Silencio (0%)' : `Volumen: ${volume}%`;
      hud.dataset.visible = 'true';
      if (hudTimer) clearTimeout(hudTimer);
      hudTimer = setTimeout(() => {
        hud.dataset.visible = 'false';
      }, 900);
    }

    document.addEventListener(
      'wheel',
      (e) => {
        if (e.ctrlKey || e.metaKey || e.altKey) return;
        const target = e.target instanceof Element ? e.target : null;
        if (!target) return;

        const player = target.closest('#movie_player');
        if (!player || target.closest('ytd-video-preview, #inline-preview-player')) return;

        const dy = e.deltaY;
        if (!dy) return;

        e.preventDefault();
        e.stopPropagation();

        const now = Date.now();
        if (now - lastWheelAt > 300) {
          wheelAccum = 0;
        }
        lastWheelAt = now;

        let step = 0;
        if (e.deltaMode !== 0 || Math.abs(dy) >= 20) {
          step = dy < 0 ? 1 : -1;
          wheelAccum = 0;
        } else {
          wheelAccum += dy;
          if (Math.abs(wheelAccum) >= 25) {
            step = wheelAccum < 0 ? 1 : -1;
            wheelAccum = 0;
          }
        }
        if (step === 0) return;

        const video = player.querySelector('video');
        const currentVol =
          typeof player.getVolume === 'function'
            ? Math.round(player.getVolume())
            : Math.round((video ? video.volume : 1) * 100);

        if (step > 0) {
          if (typeof player.isMuted === 'function' && player.isMuted() && typeof player.unMute === 'function') {
            player.unMute();
          } else if (video && video.muted) {
            video.muted = false;
          }
        }

        const nextVol = Math.max(0, Math.min(100, currentVol + step));
        if (typeof player.setVolume === 'function') {
          player.setVolume(nextVol);
        } else if (video) {
          video.volume = nextVol / 100;
        }

        showVolumeHud(player, nextVol);
      },
      { passive: false, capture: true }
    );
  }
})();
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AppMode {
    Music,
    YouTube,
}

impl AppMode {
    fn url(self) -> &'static str {
        match self {
            AppMode::Music => "https://music.youtube.com",
            AppMode::YouTube => "https://www.youtube.com",
        }
    }

    fn window_title(self) -> &'static str {
        match self {
            AppMode::Music => "YouTube Music — YouTube Desktop",
            AppMode::YouTube => "YouTube — YouTube Desktop",
        }
    }
}

#[derive(Debug, Default)]
struct PipState {
    active: bool,
    prev_size: Option<PhysicalSize<u32>>,
    prev_position: Option<PhysicalPosition<i32>>,
    prev_maximized: bool,
    prev_fullscreen: bool,
}

#[derive(Debug)]
struct AppState {
    current_mode: AppMode,
    window_counter: u64,
    active_label: Option<String>,
    last_zoom_host: Option<String>,
    pip: PipState,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            current_mode: AppMode::Music,
            window_counter: 0,
            active_label: None,
            last_zoom_host: None,
            pip: PipState::default(),
        }
    }
}

/// Switches the active WebView to `mode` inside the existing window when one
/// is open, or creates the initial window if none exists yet.
pub fn switch_mode(app: &AppHandle, mode: AppMode) {
    switch_to_mode_url(app, mode, mode.url());
}

fn switch_to_mode_url(app: &AppHandle, mode: AppMode, target_url: &str) {
    let Ok(parsed_url) = Url::parse(target_url) else {
        eprintln!("URL inválida para abrir en WebView: {target_url}");
        return;
    };

    if let Some(win) = active_window(app) {
        let prev_mode = {
            let state = app.state::<Mutex<AppState>>();
            let mut guard = state.lock().expect("AppState mutex poisoned");
            let prev = guard.current_mode;
            guard.current_mode = mode;
            prev
        };

        if prev_mode == AppMode::YouTube && mode == AppMode::Music {
            remove_pip_css(&win);
        }

        let _ = win.set_title(mode.window_title());
        let _ = win.navigate(parsed_url);
        show_and_focus(&win);
        return;
    }

    open_mode_with_url(app, mode, target_url);
}

fn open_mode_with_url(app: &AppHandle, mode: AppMode, target_url: &str) {
    let Ok(parsed_url) = Url::parse(target_url) else {
        eprintln!("URL inválida para abrir en WebView: {target_url}");
        return;
    };

    let prev_geometry = active_window(app).map(|win| {
        let maximized = win.is_maximized().unwrap_or(false);
        let size = if maximized { None } else { win.inner_size().ok() };
        let pos = if maximized { None } else { win.outer_position().ok() };
        (maximized, size, pos)
    });

    let new_label = {
        let state = app.state::<Mutex<AppState>>();
        let mut guard = state.lock().expect("AppState mutex poisoned");
        guard.window_counter += 1;
        let label = format!("main-{}", guard.window_counter);
        guard.current_mode = mode;
        guard.active_label = Some(label.clone());
        guard.last_zoom_host = parsed_url.host_str().map(str::to_ascii_lowercase);
        guard.pip = PipState::default();
        label
    };

    let page_load_app = app.clone();
    let mut builder = WebviewWindowBuilder::new(app, &new_label, WebviewUrl::External(parsed_url))
        .title(mode.window_title())
        .inner_size(DEFAULT_WIDTH, DEFAULT_HEIGHT)
        .initialization_script(PAGE_ENHANCER_SCRIPT)
        .zoom_hotkeys_enabled(true)
        .on_page_load(move |window, payload| {
            if matches!(payload.event(), PageLoadEvent::Finished) {
                if let Some(host) = payload.url().host_str().map(str::to_ascii_lowercase) {
                    let should_apply = {
                        let state = page_load_app.state::<Mutex<AppState>>();
                        let mut guard = state.lock().expect("AppState mutex poisoned");
                        if guard.last_zoom_host.as_deref() != Some(host.as_str()) {
                            guard.last_zoom_host = Some(host);
                            true
                        } else {
                            false
                        }
                    };
                    if should_apply {
                        let _ = window.set_zoom(DEFAULT_ZOOM);
                    }
                }
            }
        })
        .resizable(true)
        .focused(true);

    if prev_geometry.is_none() {
        builder = builder.center();
    }

    if let Ok(window_menu) = build_app_menu(app) {
        builder = builder.menu(window_menu);
    }

    let new_window = match builder.build() {
        Ok(win) => win,
        Err(err) => {
            eprintln!("Error creando WebviewWindow {new_label}: {err}");
            return;
        }
    };

    if let Some((maximized, prev_size, prev_pos)) = prev_geometry {
        if let Some(size) = prev_size {
            let _ = new_window.set_size(Size::Physical(size));
        }
        if let Some(pos) = prev_pos {
            let _ = new_window.set_position(Position::Physical(pos));
        }
        if maximized {
            let _ = new_window.maximize();
        }
    }

    configure_webview(&new_window, app);
    let _ = new_window.set_zoom(DEFAULT_ZOOM);

    // Detach each old window's HMENU before calling destroy() so Win32 DestroyWindow
    // never invalidates menu state, and bypass CloseRequested minimize-to-tray.
    for (label, win) in app.webview_windows() {
        if label != new_label {
            let _ = win.remove_menu();
            let _ = win.destroy();
        }
    }

    let _ = new_window.show();
    let _ = new_window.set_focus();
}

#[cfg(windows)]
fn configure_webview(window: &WebviewWindow, app: &AppHandle) {
    use webview2_com::{
        AcceleratorKeyPressedEventHandler,
        Microsoft::Web::WebView2::Win32::{
            ICoreWebView2Settings6, COREWEBVIEW2_KEY_EVENT_KIND,
            COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
            COREWEBVIEW2_PHYSICAL_KEY_STATUS,
        },
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_F11, VK_MENU, VK_NUMPAD1, VK_NUMPAD2, VK_SHIFT,
    };
    use windows_core::Interface;

    let app_handle = app.clone();
    let _ = window.with_webview(move |webview| {
        let controller = webview.controller();

        unsafe {
            if let Ok(core) = controller.CoreWebView2() {
                if let Ok(settings) = core.Settings() {
                    let _ = settings.SetIsStatusBarEnabled(false);
                    if let Ok(settings6) = settings.cast::<ICoreWebView2Settings6>() {
                        let _ = settings6.SetIsSwipeNavigationEnabled(false);
                    }
                }
            }

            let handler = AcceleratorKeyPressedEventHandler::create(Box::new(
                move |_controller, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };

                    let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
                    if args.KeyEventKind(&mut kind).is_err() {
                        return Ok(());
                    }
                    if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                        && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN
                    {
                        return Ok(());
                    }

                    let mut status = COREWEBVIEW2_PHYSICAL_KEY_STATUS::default();
                    if args.PhysicalKeyStatus(&mut status).is_err() || status.WasKeyDown.as_bool() {
                        return Ok(());
                    }

                    let mut vk = 0u32;
                    if args.VirtualKey(&mut vk).is_err() {
                        return Ok(());
                    }

                    let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
                    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                    let alt = status.IsMenuKeyDown.as_bool()
                        || GetKeyState(VK_MENU.0 as i32) < 0;

                    let action = match (ctrl, shift, alt, vk) {
                        (true, false, false, k) if k == b'1' as u32 || k == VK_NUMPAD1.0 as u32 => {
                            Some(MENU_MODE_MUSIC)
                        }
                        (true, false, false, k) if k == b'2' as u32 || k == VK_NUMPAD2.0 as u32 => {
                            Some(MENU_MODE_YOUTUBE)
                        }
                        (false, false, true, k) if k == b'P' as u32 => Some(MENU_TOGGLE_PIP),
                        (false, false, false, k) if k == VK_F11.0 as u32 => {
                            Some(MENU_TOGGLE_FULLSCREEN)
                        }
                        (true, true, false, k) if k == b'V' as u32 => Some(MENU_OPEN_CLIPBOARD),
                        (true, true, false, k) if k == b'R' as u32 => Some(MENU_FREE_RAM),
                        (true, false, false, k) if k == b'Q' as u32 => Some(MENU_QUIT),
                        _ => None,
                    };

                    if let Some(action_id) = action {
                        let _ = args.SetHandled(true);
                        let app_clone = app_handle.clone();
                        std::thread::spawn(move || {
                            handle_menu_action(&app_clone, action_id);
                        });
                    }

                    Ok(())
                },
            ));

            let mut token = 0i64;
            let _ = controller.add_AcceleratorKeyPressed(&handler, &mut token);
        }
    });
}

#[cfg(not(windows))]
fn configure_webview(_window: &WebviewWindow, _app: &AppHandle) {}

#[cfg(windows)]
fn set_webview_memory_level(window: &WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        ICoreWebView2_19, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
    };
    use windows_core::Interface;

    let _ = window.with_webview(move |webview| unsafe {
        if let Ok(core) = webview.controller().CoreWebView2() {
            if let Ok(core19) = core.cast::<ICoreWebView2_19>() {
                let level = if low {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
                } else {
                    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
                };
                let _ = core19.SetMemoryUsageTargetLevel(level);
            }
        }
    });
}

#[cfg(not(windows))]
fn set_webview_memory_level(_window: &WebviewWindow, _low: bool) {}

fn active_window(app: &AppHandle) -> Option<WebviewWindow> {
    let label = {
        let state = app.state::<Mutex<AppState>>();
        let guard = state.lock().ok()?;
        guard.active_label.clone()
    };

    if let Some(lbl) = label {
        if let Some(win) = app.get_webview_window(&lbl) {
            return Some(win);
        }
    }

    app.webview_windows().into_values().next()
}

fn show_and_focus(win: &WebviewWindow) {
    set_webview_memory_level(win, false);
    let _ = win.show();
    let _ = win.unminimize();
    let _ = win.set_focus();
}

fn hide_to_tray(win: &WebviewWindow) {
    let _ = win.hide();
    set_webview_memory_level(win, true);
}

fn toggle_window_visibility(app: &AppHandle) {
    let Some(win) = active_window(app) else {
        let mode = app
            .state::<Mutex<AppState>>()
            .lock()
            .map(|g| g.current_mode)
            .unwrap_or(AppMode::Music);
        switch_mode(app, mode);
        return;
    };

    let is_visible = win.is_visible().unwrap_or(false);
    let is_minimized = win.is_minimized().unwrap_or(false);

    if is_visible && !is_minimized {
        hide_to_tray(&win);
    } else {
        show_and_focus(&win);
    }
}

fn hide_active_window(app: &AppHandle) {
    if let Some(win) = active_window(app) {
        hide_to_tray(&win);
    }
}

fn reload_free_ram(app: &AppHandle) {
    let current_mode = {
        let state = app.state::<Mutex<AppState>>();
        let guard = state.lock().expect("AppState mutex poisoned");
        guard.current_mode
    };

    let target_url = active_window(app)
        .and_then(|win| win.url().ok())
        .filter(|u| classify_youtube_url(u) == Some(current_mode))
        .map(|u| u.to_string())
        .unwrap_or_else(|| current_mode.url().to_string());

    open_mode_with_url(app, current_mode, &target_url);
}

fn toggle_fullscreen(app: &AppHandle) {
    let Some(win) = active_window(app) else {
        return;
    };

    show_and_focus(&win);
    let is_fs = win.is_fullscreen().unwrap_or(false);
    let _ = win.set_fullscreen(!is_fs);
}

fn toggle_pip(app: &AppHandle) {
    let Some(win) = active_window(app) else {
        return;
    };

    show_and_focus(&win);

    let (currently_active, current_mode, saved_pip) = {
        let state = app.state::<Mutex<AppState>>();
        let mut guard = state.lock().expect("AppState mutex poisoned");
        let active = guard.pip.active;
        let mode = guard.current_mode;
        let prev = if active {
            Some(std::mem::take(&mut guard.pip))
        } else {
            None
        };
        (active, mode, prev)
    };

    if currently_active {
        if let Some(prev) = saved_pip {
            exit_pip(&win, prev);
        }
    } else {
        enter_pip(app, &win, current_mode);
    }
}

fn enter_pip(app: &AppHandle, win: &WebviewWindow, current_mode: AppMode) {
    let was_fullscreen = win.is_fullscreen().unwrap_or(false);
    let was_maximized = win.is_maximized().unwrap_or(false);

    if was_fullscreen {
        let _ = win.set_fullscreen(false);
    }
    if was_maximized {
        let _ = win.unmaximize();
    }

    let prev_size = win.inner_size().ok();
    let prev_position = win.outer_position().ok();

    {
        let state = app.state::<Mutex<AppState>>();
        let mut guard = state.lock().expect("AppState mutex poisoned");
        guard.pip = PipState {
            active: true,
            prev_size,
            prev_position,
            prev_maximized: was_maximized,
            prev_fullscreen: was_fullscreen,
        };
    }

    let _ = win.set_always_on_top(true);
    let _ = win.set_size(Size::Logical(tauri::LogicalSize::new(PIP_WIDTH, PIP_HEIGHT)));
    position_pip_bottom_right(win);

    // Apply video-only PiP styling exclusively on youtube.com (never on music.youtube.com).
    let is_youtube_video_site = current_mode == AppMode::YouTube
        && win
            .url()
            .ok()
            .and_then(|u| classify_youtube_url(&u))
            != Some(AppMode::Music);

    if is_youtube_video_site {
        let script = r#"
(() => {
  const id = 'yt-desktop-pip-style';
  let style = document.getElementById(id);
  if (!style) {
    style = document.createElement('style');
    style.id = id;
    style.textContent = `
      html, body {
        overflow: hidden !important;
        background: #000 !important;
      }
      ytd-masthead, #masthead-container {
        display: none !important;
      }
      .html5-video-player, #movie_player {
        position: fixed !important;
        inset: 0 !important;
        width: 100vw !important;
        height: 100vh !important;
        z-index: 999999 !important;
        background: #000 !important;
      }
    `;
    (document.head || document.documentElement).appendChild(style);
  }
  window.dispatchEvent(new Event('resize'));
})();
"#;
        let _ = win.eval(script);
    }

    let _ = win.set_focus();
}

fn remove_pip_css(win: &WebviewWindow) {
    let cleanup_script = r#"
(() => {
  const style = document.getElementById('yt-desktop-pip-style');
  if (style) style.remove();
  window.dispatchEvent(new Event('resize'));
})();
"#;
    let _ = win.eval(cleanup_script);
}

fn exit_pip(win: &WebviewWindow, prev: PipState) {
    remove_pip_css(win);
    let _ = win.set_always_on_top(false);

    if let Some(size) = prev.prev_size {
        let _ = win.set_size(Size::Physical(size));
    }
    if let Some(pos) = prev.prev_position {
        let _ = win.set_position(Position::Physical(pos));
    }
    if prev.prev_maximized {
        let _ = win.maximize();
    }
    if prev.prev_fullscreen {
        let _ = win.set_fullscreen(true);
    }

    let _ = win.set_focus();
}

fn position_pip_bottom_right(win: &WebviewWindow) {
    let monitor = win
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| win.primary_monitor().ok().flatten());

    let Some(monitor) = monitor else {
        return;
    };

    let scale = monitor.scale_factor();
    let work_area = monitor.work_area();
    let margin = (PIP_MARGIN_LOGICAL * scale).round() as i32;

    let outer_size = win.outer_size().unwrap_or(PhysicalSize::new(
        (PIP_WIDTH * scale).round() as u32,
        (PIP_HEIGHT * scale).round() as u32,
    ));

    let target_x = work_area.position.x + work_area.size.width as i32 - outer_size.width as i32 - margin;
    let target_y = work_area.position.y + work_area.size.height as i32 - outer_size.height as i32 - margin;

    let _ = win.set_position(Position::Physical(PhysicalPosition::new(
        target_x.max(work_area.position.x),
        target_y.max(work_area.position.y),
    )));
}

fn classify_youtube_url(url: &Url) -> Option<AppMode> {
    if url.scheme() != "http" && url.scheme() != "https" {
        return None;
    }

    let host = url.host_str()?.to_ascii_lowercase();
    match host.as_str() {
        "music.youtube.com" => Some(AppMode::Music),
        "youtube.com" | "www.youtube.com" | "m.youtube.com" | "youtu.be" => {
            Some(AppMode::YouTube)
        }
        _ => None,
    }
}

fn parse_clipboard_youtube_url(raw: &str) -> Option<(Url, AppMode)> {
    let trimmed = raw.trim().trim_matches(|c| c == '"' || c == '\'');
    if trimmed.is_empty() {
        return None;
    }

    let candidate = if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_string()
    } else if trimmed.starts_with("youtube.com/")
        || trimmed.starts_with("www.youtube.com/")
        || trimmed.starts_with("m.youtube.com/")
        || trimmed.starts_with("music.youtube.com/")
        || trimmed.starts_with("youtu.be/")
    {
        format!("https://{trimmed}")
    } else {
        return None;
    };

    let parsed = Url::parse(&candidate).ok()?;
    let mode = classify_youtube_url(&parsed)?;
    Some((parsed, mode))
}

fn open_clipboard_link(app: &AppHandle) {
    let Ok(mut clipboard) = Clipboard::new() else {
        eprintln!("No se pudo acceder al portapapeles.");
        return;
    };

    let Ok(text) = clipboard.get_text() else {
        return;
    };

    let Some((parsed_url, target_mode)) = parse_clipboard_youtube_url(&text) else {
        eprintln!("El portapapeles no contiene una URL válida de YouTube.");
        return;
    };

    switch_to_mode_url(app, target_mode, parsed_url.as_str());
}

fn build_app_menu(app: &AppHandle) -> tauri::Result<Menu<tauri::Wry>> {
    let nav_menu = SubmenuBuilder::new(app, "Navegación")
        .item(&MenuItem::with_id(
            app,
            MENU_MODE_MUSIC,
            "YouTube Music",
            true,
            Some("CmdOrCtrl+1"),
        )?)
        .item(&MenuItem::with_id(
            app,
            MENU_MODE_YOUTUBE,
            "YouTube",
            true,
            Some("CmdOrCtrl+2"),
        )?)
        .separator()
        .item(&MenuItem::with_id(
            app,
            MENU_OPEN_CLIPBOARD,
            "Abrir link del portapapeles",
            true,
            Some("CmdOrCtrl+Shift+V"),
        )?)
        .item(&MenuItem::with_id(
            app,
            MENU_FREE_RAM,
            "Liberar RAM / Recargar",
            true,
            Some("CmdOrCtrl+Shift+R"),
        )?)
        .separator()
        .item(&MenuItem::with_id(
            app,
            MENU_QUIT,
            "Salir",
            true,
            Some("CmdOrCtrl+Q"),
        )?)
        .build()?;

    let window_menu = SubmenuBuilder::new(app, "Ventana")
        .item(&MenuItem::with_id(
            app,
            MENU_TOGGLE_PIP,
            "Modo Picture-in-Picture (PiP)",
            true,
            Some("Alt+P"),
        )?)
        .item(&MenuItem::with_id(
            app,
            MENU_TOGGLE_FULLSCREEN,
            "Pantalla completa",
            true,
            Some("F11"),
        )?)
        .item(&MenuItem::with_id(
            app,
            MENU_RESET_ZOOM,
            "Zoom al 90% (Por defecto)",
            true,
            None::<&str>,
        )?)
        .separator()
        .item(&MenuItem::with_id(
            app,
            MENU_HIDE_TO_TRAY,
            "Minimizar a la bandeja",
            true,
            None::<&str>,
        )?)
        .build()?;

    MenuBuilder::new(app)
        .item(&nav_menu)
        .item(&window_menu)
        .build()
}

fn setup_tray(app: &AppHandle) -> tauri::Result<()> {
    let show_hide = MenuItem::with_id(
        app,
        MENU_SHOW_HIDE,
        "Mostrar / Ocultar ventana",
        true,
        None::<&str>,
    )?;
    let mode_music = MenuItem::with_id(
        app,
        MENU_MODE_MUSIC,
        "YouTube Music (Ctrl+1)",
        true,
        None::<&str>,
    )?;
    let mode_youtube = MenuItem::with_id(
        app,
        MENU_MODE_YOUTUBE,
        "YouTube (Ctrl+2)",
        true,
        None::<&str>,
    )?;
    let toggle_pip_item = MenuItem::with_id(
        app,
        MENU_TOGGLE_PIP,
        "Modo Picture-in-Picture (Alt+P)",
        true,
        None::<&str>,
    )?;
    let open_clip = MenuItem::with_id(
        app,
        MENU_OPEN_CLIPBOARD,
        "Abrir link del portapapeles (Ctrl+Shift+V)",
        true,
        None::<&str>,
    )?;
    let free_ram = MenuItem::with_id(
        app,
        MENU_FREE_RAM,
        "Liberar RAM (Ctrl+Shift+R)",
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, MENU_QUIT, "Salir (Ctrl+Q)", true, None::<&str>)?;

    let tray_menu = MenuBuilder::new(app)
        .item(&show_hide)
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&mode_music)
        .item(&mode_youtube)
        .item(&toggle_pip_item)
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&open_clip)
        .item(&free_ram)
        .item(&PredefinedMenuItem::separator(app)?)
        .item(&quit)
        .build()?;

    let mut tray_builder = TrayIconBuilder::new()
        .menu(&tray_menu)
        .tooltip("YouTube Desktop")
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app_handle = tray.app_handle().clone();
                std::thread::spawn(move || {
                    toggle_window_visibility(&app_handle);
                });
            }
        });

    if let Some(icon) = app.default_window_icon() {
        tray_builder = tray_builder.icon(icon.clone());
    }

    tray_builder.build(app)?;
    Ok(())
}

fn reset_zoom_default(app: &AppHandle) {
    if let Some(win) = active_window(app) {
        let _ = win.set_zoom(DEFAULT_ZOOM);
    }
}

fn handle_menu_action(app: &AppHandle, id: &str) {
    match id {
        MENU_SHOW_HIDE => toggle_window_visibility(app),
        MENU_MODE_MUSIC => switch_mode(app, AppMode::Music),
        MENU_MODE_YOUTUBE => switch_mode(app, AppMode::YouTube),
        MENU_TOGGLE_PIP => toggle_pip(app),
        MENU_TOGGLE_FULLSCREEN => toggle_fullscreen(app),
        MENU_RESET_ZOOM => reset_zoom_default(app),
        MENU_OPEN_CLIPBOARD => open_clipboard_link(app),
        MENU_FREE_RAM => reload_free_ram(app),
        MENU_HIDE_TO_TRAY => hide_active_window(app),
        MENU_QUIT => app.exit(0),
        _ => {}
    }
}

pub fn run() {
    tauri::Builder::default()
        .manage(Mutex::new(AppState::default()))
        .setup(|app| {
            let handle = app.handle();
            setup_tray(handle)?;
            switch_mode(handle, AppMode::Music);
            Ok(())
        })
        .on_menu_event(|app, event| {
            let app_handle = app.clone();
            let id = event.id().as_ref().to_string();
            std::thread::spawn(move || {
                handle_menu_action(&app_handle, &id);
            });
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                if let Some(webview_win) = window.app_handle().get_webview_window(window.label()) {
                    hide_to_tray(&webview_win);
                } else {
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("Error al iniciar YouTube Desktop");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_music_youtube_urls() {
        let (url, mode) =
            parse_clipboard_youtube_url("  https://music.youtube.com/watch?v=dQw4w9WgXcQ  ")
                .expect("should parse music URL");
        assert_eq!(mode, AppMode::Music);
        assert_eq!(url.host_str(), Some("music.youtube.com"));

        let (_, mode_no_scheme) =
            parse_clipboard_youtube_url("music.youtube.com/playlist?list=PL123")
                .expect("should parse music URL without scheme");
        assert_eq!(mode_no_scheme, AppMode::Music);
    }

    #[test]
    fn parses_youtube_and_youtu_be_urls() {
        for raw in [
            "https://www.youtube.com/watch?v=abc123",
            "https://youtube.com/shorts/xyz",
            "https://m.youtube.com/watch?v=abc123",
            "https://youtu.be/abc123",
            "\"youtu.be/abc123?t=42\"",
        ] {
            let (_, mode) = parse_clipboard_youtube_url(raw).expect("should parse YouTube URL");
            assert_eq!(mode, AppMode::YouTube, "failed on {raw}");
        }
    }

    #[test]
    fn rejects_invalid_or_spoofed_urls() {
        for raw in [
            "",
            "   ",
            "not a url",
            "https://notyoutube.com/watch?v=123",
            "https://youtube.com.evil.example/watch?v=123",
            "ftp://youtube.com/watch?v=123",
            "javascript:alert(1)",
        ] {
            assert!(
                parse_clipboard_youtube_url(raw).is_none(),
                "should reject {raw}"
            );
        }
    }
}
