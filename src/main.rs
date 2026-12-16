#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod device_resolver;
mod models;
mod powercfg;
mod raw_input;
mod theme;

use serde::Serialize;
use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::platform::windows::WindowExtWindows;
use tao::window::{Theme as TaoTheme, WindowBuilder};
use wry::{WebContext, WebView, WebViewBuilder};

use crate::app::{AppController, FrontendCommand, ToastPayload, UserEvent};

const HTML_TEMPLATE: &str = include_str!("../ui/index.html");
const CSS_SOURCE: &str = include_str!("../ui/styles.css");
const JS_SOURCE: &str = include_str!("../ui/app.js");

fn build_embedded_html(initial_theme: &str) -> String {
    HTML_TEMPLATE
        .replace("__INITIAL_THEME__", initial_theme)
        .replace("/*__STYLES__*/", CSS_SOURCE)
        .replace("/*__SCRIPT__*/", JS_SOURCE)
}

fn push_js_event<T: Serialize>(webview: &WebView, handler: &str, payload: &T) {
    if let Ok(json) = serde_json::to_string(payload) {
        let script = format!("window.__wg && window.__wg.{handler}({json});");
        let _ = webview.evaluate_script(&script);
    }
}

fn main() {
    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();

    let system_is_dark = theme::is_system_dark_mode();
    let saved_theme_mode = theme::load_saved_theme_mode();
    let initial_dark = saved_theme_mode.resolve_is_dark(system_is_dark);

    let mut builder = WindowBuilder::new()
        .with_title("WakeGuard")
        .with_inner_size(LogicalSize::new(1180.0, 760.0))
        .with_min_inner_size(LogicalSize::new(860.0, 560.0));

    if let Some(icon) = theme::build_app_icon() {
        builder = builder.with_window_icon(Some(icon));
    }

    let window = builder.build(&event_loop).expect("failed to create window");
    let hwnd = window.hwnd();
    theme::apply_window_backdrop(hwnd, initial_dark);

    let bg_rgba = if initial_dark {
        (27, 30, 36, 255)
    } else {
        (242, 245, 249, 255)
    };

    let ipc_proxy = proxy.clone();
    let html = build_embedded_html(if initial_dark { "dark" } else { "light" });

    let data_dir = theme::app_data_dir().join("WebView2");
    let _ = std::fs::create_dir_all(&data_dir);
    let mut web_context = WebContext::new(Some(data_dir));

    let webview = WebViewBuilder::new_with_web_context(&mut web_context)
        .with_background_color(bg_rgba)
        .with_devtools(cfg!(debug_assertions))
        .with_ipc_handler(move |req| {
            let _ = ipc_proxy.send_event(UserEvent::IpcMessage(req.body().to_string()));
        })
        .with_html(html)
        .build(&window)
        .expect("failed to create WebView2");

    let mut controller = AppController::new(proxy.clone(), system_is_dark, saved_theme_mode);

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent {
                event: WindowEvent::ThemeChanged(new_theme),
                ..
            } => {
                controller.system_is_dark = matches!(new_theme, TaoTheme::Dark);
                controller.apply_window_theme(hwnd);
                push_js_event(&webview, "onState", &controller.snapshot());
            }
            Event::UserEvent(user_event) => match user_event {
                UserEvent::IpcMessage(raw) => {
                    let Ok(cmd) = serde_json::from_str::<FrontendCommand>(&raw) else {
                        return;
                    };

                    match cmd {
                        FrontendCommand::Ready => {
                            push_js_event(&webview, "onState", &controller.snapshot());
                        }
                        FrontendCommand::Refresh => {
                            controller.spawn_refresh_all();
                            push_js_event(&webview, "onState", &controller.snapshot());
                        }
                        FrontendCommand::SetWake {
                            names,
                            enable,
                            reason,
                        } => {
                            if !controller.is_admin {
                                push_js_event(
                                    &webview,
                                    "onRequireElevation",
                                    &serde_json::json!({ "reason": reason }),
                                );
                                return;
                            }
                            controller.start_wake_change(names, enable);
                            push_js_event(&webview, "onState", &controller.snapshot());
                        }
                        FrontendCommand::ToggleRadar { listening } => {
                            if listening {
                                controller.raw_input.start();
                                controller.status_message =
                                    "Live Input Radar active — wiggle a mouse or press a key."
                                        .to_string();
                            } else {
                                controller.raw_input.stop();
                                controller.status_message = "Live Input Radar paused.".to_string();
                            }
                            controller.status_is_error = false;
                            push_js_event(&webview, "onState", &controller.snapshot());
                        }
                        FrontendCommand::ClearRadar => {
                            controller.clear_radar();
                            push_js_event(&webview, "onState", &controller.snapshot());
                        }
                        FrontendCommand::Elevate => {
                            if powercfg::restart_as_administrator() {
                                *control_flow = ControlFlow::Exit;
                            } else {
                                controller.status_message =
                                    "Elevation cancelled or blocked by UAC.".to_string();
                                controller.status_is_error = true;
                                push_js_event(&webview, "onState", &controller.snapshot());
                                push_js_event(
                                    &webview,
                                    "onToast",
                                    &ToastPayload {
                                        message: "Administrator elevation was cancelled."
                                            .to_string(),
                                        kind: "error",
                                    },
                                );
                            }
                        }
                        FrontendCommand::SetThemeMode { mode } => {
                            controller.theme_mode = mode;
                            theme::save_theme_mode(mode);
                            controller.apply_window_theme(hwnd);
                            push_js_event(&webview, "onState", &controller.snapshot());
                        }
                    }
                }
                UserEvent::FlushRawInput => {
                    if let Some(update) = controller.flush_raw_inputs() {
                        push_js_event(&webview, "onRadarUpdate", &update);
                    }
                }
                UserEvent::DevicesLoaded(res) => {
                    controller.on_devices_loaded(res);
                    push_js_event(&webview, "onState", &controller.snapshot());
                }
                UserEvent::LastWakeLoaded(info) => {
                    controller.on_last_wake_loaded(info);
                    push_js_event(&webview, "onState", &controller.snapshot());
                }
                UserEvent::BatchWakeApplied {
                    enable,
                    total,
                    succeeded,
                    errors,
                    devices,
                } => {
                    let toast =
                        controller.on_batch_applied(enable, total, succeeded, errors, devices);
                    push_js_event(&webview, "onState", &controller.snapshot());
                    push_js_event(&webview, "onToast", &toast);
                }
            },
            _ => {}
        }
    });
}
