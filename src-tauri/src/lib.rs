use std::collections::HashSet;
use std::sync::Mutex;
use std::time::Duration;

use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveDate, NaiveDateTime, NaiveTime};
use serde::{Deserialize, Serialize};
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_updater::UpdaterExt;

/// How often the background reminder thread wakes up to look for due reminders.
const TICK: Duration = Duration::from_secs(5);
/// A reminder still fires when its moment was missed by a little (PC waking from sleep,
/// app starting just after the minute) — but not hours late.
const GRACE_SECONDS: i64 = 120;

/// One calendar event as stored by the web UI (`glass-cal`), mirrored into Rust memory so
/// reminders keep working while the window is hidden in the tray.
#[derive(Clone, Debug, Serialize, Deserialize)]
struct CalEvent {
    #[serde(default)]
    id: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    date: String,
    #[serde(default)]
    time: String,
    #[serde(default)]
    repeat: String,
    #[serde(default)]
    until: String,
    #[serde(default)]
    skip: Vec<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
struct NotifySettings {
    enabled: bool,
    ten: bool,
}

impl Default for NotifySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            ten: true,
        }
    }
}

#[derive(Default)]
struct AppState {
    events: Mutex<Vec<CalEvent>>,
    settings: Mutex<NotifySettings>,
    /// Dedupe keys: `event id|date|time(HH:MM)|offset minutes before the event`.
    sent: Mutex<HashSet<String>>,
}

fn parse_date(value: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()
}

fn parse_time(value: &str) -> Option<NaiveTime> {
    NaiveTime::parse_from_str(value, "%H:%M")
        .or_else(|_| NaiveTime::parse_from_str(value, "%H:%M:%S"))
        .ok()
}

/// Same recurrence rule as `hits()` in `dist/index.html`.
fn occurs_on(event: &CalEvent, date: NaiveDate, base: NaiveDate) -> bool {
    if date < base {
        return false;
    }
    if let Some(until) = parse_date(&event.until) {
        if date > until {
            return false;
        }
    }
    let key = date.format("%Y-%m-%d").to_string();
    if event.skip.iter().any(|skipped| skipped == &key) {
        return false;
    }
    match event.repeat.as_str() {
        "" => date == base,
        "d" => true,
        "w" => date.weekday() == base.weekday(),
        "m" => date.day() == base.day(),
        "y" => date.month() == base.month() && date.day() == base.day(),
        _ => false,
    }
}

fn notify(app: &AppHandle, title: &str, body: &str) -> Result<(), String> {
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|e| e.to_string())
}

/// Sends a Windows toast right now. Called by the "테스트 알림" button and the tray menu.
#[tauri::command]
fn test_notify(app: AppHandle) -> Result<(), String> {
    notify(
        &app,
        "글래스 캘린더 알림 테스트",
        "이렇게 알림이 표시돼요. 일정 시간이 되면 정각과 10분 전에 알려 드릴게요.",
    )
}

/// The web UI pushes its full event list here whenever `glass-cal` changes.
#[tauri::command]
fn sync_events(events: Vec<CalEvent>, state: State<'_, AppState>) {
    if let Ok(mut guard) = state.events.lock() {
        *guard = events;
    }
}

#[tauri::command]
fn set_notify(enabled: bool, ten: bool, state: State<'_, AppState>) -> NotifySettings {
    let next = NotifySettings { enabled, ten };
    if let Ok(mut guard) = state.settings.lock() {
        *guard = next;
    }
    next
}

#[tauri::command]
fn get_autostart(app: AppHandle) -> Result<bool, String> {
    app.autolaunch().is_enabled().map_err(|e| e.to_string())
}

#[tauri::command]
fn set_autostart(app: AppHandle, enabled: bool) -> Result<bool, String> {
    let manager = app.autolaunch();
    let changed = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    changed.map_err(|e| e.to_string())?;
    manager.is_enabled().map_err(|e| e.to_string())
}

/// What the web UI needs to know about an available update.
#[derive(Clone, Debug, Serialize)]
struct UpdateInfo {
    version: String,
    date: Option<String>,
    body: Option<String>,
}

/// Emitted on the `update-progress` event while an update package downloads.
#[derive(Clone, Debug, Serialize)]
struct UpdateProgress {
    downloaded: u64,
    total: Option<u64>,
}

/// Asks GitHub Releases (`latest.json`) whether a newer signed version exists.
/// Returns `Ok(None)` when this is already the latest version.
#[tauri::command]
async fn check_update(app: AppHandle) -> Result<Option<UpdateInfo>, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    match updater.check().await {
        Ok(Some(update)) => Ok(Some(UpdateInfo {
            version: update.version.clone(),
            date: update.date.map(|d| d.to_string()),
            body: update.body.clone(),
        })),
        Ok(None) => Ok(None),
        Err(e) => Err(e.to_string()),
    }
}

/// Downloads the available update, verifies its signature and installs it.
/// Progress is sent to the web UI as `update-progress` events.
/// On Windows the installed update relaunches the app (the installer handles the restart).
#[tauri::command]
async fn install_update(app: AppHandle) -> Result<(), String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    let update = updater
        .check()
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "no update available".to_string())?;
    let handle = app.clone();
    let finish_handle = app.clone();
    let mut downloaded: u64 = 0;
    update
        .download_and_install(
            move |chunk, total| {
                downloaded += chunk as u64;
                let _ = handle.emit(
                    "update-progress",
                    UpdateProgress {
                        downloaded,
                        total,
                    },
                );
            },
            move || {
                let _ = finish_handle.emit("update-downloaded", ());
            },
        )
        .await
        .map_err(|e| e.to_string())?;
    Ok(())
}

/// Fallback restart used if the process plugin's relaunch command is unavailable.
#[tauri::command]
fn restart_app(app: AppHandle) {
    app.restart();
}

/// Looks for reminders that became due since the last tick and shows a toast for each one.
fn check_due(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = match state.settings.lock() {
        Ok(guard) => *guard,
        Err(_) => return,
    };
    if !settings.enabled {
        return;
    }

    let now = Local::now().naive_local();
    let today = now.date();
    let tomorrow = today.succ_opt().unwrap_or(today);
    let events = match state.events.lock() {
        Ok(guard) => guard.clone(),
        Err(_) => return,
    };
    let mut sent = match state.sent.lock() {
        Ok(guard) => guard,
        Err(_) => return,
    };

    for event in &events {
        let Some(base) = parse_date(&event.date) else {
            continue;
        };
        // Events without a time are all-day entries and carry no alarm clock.
        let Some(time) = parse_time(&event.time) else {
            continue;
        };
        let raw_title = event.title.trim();
        let title = if raw_title.is_empty() { "일정" } else { raw_title };
        let clock = time.format("%H:%M").to_string();

        // Today covers every reminder of today; tomorrow covers the "10분 전" reminder of an
        // event that starts just after midnight.
        for day in [today, tomorrow] {
            if !occurs_on(event, day, base) {
                continue;
            }
            let event_at = NaiveDateTime::new(day, time);
            let mut offsets = [0i64; 2];
            let mut count = 1;
            if settings.ten {
                offsets[1] = 10;
                count = 2;
            }
            for &offset in &offsets[..count] {
                let due = event_at - ChronoDuration::minutes(offset);
                let elapsed = (now - due).num_seconds();
                if !(0..=GRACE_SECONDS).contains(&elapsed) {
                    continue;
                }
                let key = format!("{}|{}|{}|{}", event.id, day.format("%Y-%m-%d"), clock, offset);
                if !sent.insert(key) {
                    continue;
                }
                let body = if offset == 0 {
                    format!("지금 {} 일정 시간이에요.", clock)
                } else {
                    format!("10분 뒤 {}에 일정이 있어요.", clock)
                };
                let _ = notify(app, &format!("⏰ {}", title), &body);
            }
        }
    }

    // Only today's and tomorrow's keys can still matter.
    let today_key = today.format("%Y-%m-%d").to_string();
    let tomorrow_key = tomorrow.format("%Y-%m-%d").to_string();
    sent.retain(|key| key.contains(today_key.as_str()) || key.contains(tomorrow_key.as_str()));
}

fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn build_tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "tray-open", "열기", true, None::<&str>)?;
    let test = MenuItem::with_id(app, "tray-test", "알림 테스트", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "tray-quit", "종료", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &test, &quit])?;

    let mut builder = TrayIconBuilder::with_id("glass-calendar")
        .menu(&menu)
        .tooltip("글래스 캘린더")
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "tray-open" => show_main(app),
            "tray-test" => {
                let _ = test_notify(app.clone());
            }
            "tray-quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            let restore = matches!(
                event,
                TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } | TrayIconEvent::DoubleClick {
                    button: MouseButton::Left,
                    ..
                }
            );
            if restore {
                show_main(tray.app_handle());
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

pub fn run() {
    tauri::Builder::default()
        // single-instance must come first: a second launch hands its args to this instance.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_main(app);
        }))
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![
            sync_events,
            set_notify,
            test_notify,
            get_autostart,
            set_autostart,
            check_update,
            install_update,
            restart_app
        ])
        .setup(|app| {
            build_tray(app)?;

            // Started by Windows logon (autostart enabled): stay in the tray.
            if std::env::args().any(|arg| arg == "--minimized") {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.hide();
                }
            }

            // Reminder loop lives in Rust so it keeps running while the window is hidden.
            let handle = app.handle().clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(TICK);
                check_due(&handle);
            });

            Ok(())
        })
        .on_window_event(|window, event| {
            // Closing the window (X) hides it to the tray; quit from the tray menu.
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Glass Calendar");
}
