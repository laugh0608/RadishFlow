use crate::{sample, sampling, session};
use radishflow_studio::{
    pr76_edit_session::binding::Files,
    pr76_workbench::{Command, Picker, Reply, Request},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Sender},
    },
    time::Instant,
};
use tauri::{
    Manager, RunEvent, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent,
    ipc::Channel,
    webview::{NewWindowResponse, PageLoadEvent},
};
use tauri_plugin_dialog::DialogExt;

pub enum Message {
    Loading,
    Attach(u64, Channel<Reply>, Option<Instant>),
    Request(Request, Option<Instant>),
    Picked(Picker, Result<Option<Files>, &'static str>),
    SavedPicked(Picker, Result<Option<PathBuf>, &'static str>),
    Close,
    #[cfg(all(feature = "native-smoke", debug_assertions))]
    StopSmoke,
}

pub struct Host {
    tx: Sender<Message>,
    pub page: AtomicU64,
    pub drained: AtomicBool,
    pub smoke: bool,
    tracing: bool,
}

impl Host {
    fn send(&self, message: Message) -> Result<(), &'static str> {
        self.tx.send(message).map_err(|_| "工作台会话已结束。")
    }

    fn closing(&self) -> bool {
        !self.drained.load(Ordering::Acquire) && self.send(Message::Close).is_ok()
    }
}

#[tauri::command]
fn attach_workbench(
    host: State<'_, Host>,
    page: String,
    replies: Channel<Reply>,
) -> Result<(), &'static str> {
    let current = host.page.load(Ordering::Acquire);
    if current == 0 || page != current.to_string() {
        return Err("页面已失效，请重新连接。");
    }
    host.send(Message::Attach(
        current,
        replies,
        host.tracing.then(Instant::now),
    ))
}

#[tauri::command]
fn workbench_command(host: State<'_, Host>, request: Request) -> Result<(), &'static str> {
    if matches!(request.action, Command::AttachWorkbench) {
        return Err("请先建立工作台通道。");
    }
    host.send(Message::Request(request, host.tracing.then(Instant::now)))
}

pub fn choose_saved(window: &WebviewWindow, startup: &Path, ticket: Picker) {
    let tx = window.state::<Host>().tx.clone();
    let finish = move |selection| {
        if tx.send(Message::SavedPicked(ticket, selection)).is_err() {
            eprintln!("project selection returned after shutdown");
        }
    };
    let Some(base) = startup.parent() else {
        finish(Err("无法定位应用的副本目录。"));
        return;
    };
    window
        .dialog()
        .file()
        .set_parent(window)
        .set_title("选择已保存的 acyclic.rfproj.json，原件保留")
        .set_directory(base)
        .add_filter("RadishFlow 工程", &["json"])
        .pick_file(move |file| finish(sample::saved_from_dialog(file)));
}

pub fn choose_package(window: &WebviewWindow, dir: &Path, ticket: Picker) {
    let host = window.state::<Host>();
    let tx = host.tx.clone();
    let root = dir.to_owned();
    let finish = move |files| {
        let result = sample::from_dialog(&root, files);
        if tx.send(Message::Picked(ticket, result)).is_err() {
            eprintln!("selection returned after shutdown");
        }
    };
    #[cfg(all(feature = "native-smoke", debug_assertions))]
    if host.smoke {
        finish(Some(vec![
            dir.join("full-payload.json").into(),
            dir.join("full-manifest.json").into(),
        ]));
        return;
    }
    window
        .dialog()
        .file()
        .set_parent(window)
        .set_title("同时选择 full-manifest.json 与 full-payload.json")
        .set_directory(dir)
        .add_filter("JSON", &["json"])
        .pick_files(finish);
}

fn page_event(window: WebviewWindow, event: PageLoadEvent) -> tauri::Result<()> {
    let host = window.state::<Host>();
    match event {
        PageLoadEvent::Started => {
            host.page.fetch_add(1, Ordering::AcqRel);
            if host.send(Message::Loading).is_err() {
                eprintln!("page loaded after shutdown");
            }
        }
        PageLoadEvent::Finished => {
            let page = host.page.load(Ordering::Acquire);
            let trace = if host.tracing {
                "window.__RF_TRACE__ = true;"
            } else {
                ""
            };
            window.eval(format!(
                "{trace}window.__RF_PAGE__ = '{page}'; window.dispatchEvent(new Event('rf-ready'))"
            ))?;
            #[cfg(all(feature = "native-smoke", debug_assertions))]
            if host.smoke {
                // The command-line launcher may leave the WebView in the background.
                // Focus is part of the keyboard and table-return checks.
                window.set_focus()?;
                window.eval(crate::smoke::script())?;
            }
        }
    }
    Ok(())
}

fn local_page(url: &tauri::Url) -> bool {
    matches!(
        url.as_str(),
        "tauri://localhost/" | "tauri://localhost/index.html"
    )
}

// On macOS the predefined Quit item invokes AppKit terminate: directly.
// A regular menu action goes through Tauri's preventable ExitRequested instead.
#[cfg(target_os = "macos")]
fn install_quit(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    use tauri::menu::{Menu, MenuItem, MenuItemKind, PredefinedMenuItem};
    const QUIT: &str = "quit-workbench";
    builder
        .menu(|app| {
            let menu = Menu::default(app)?;
            let top = menu.items()?;
            let application = top
                .first()
                .and_then(MenuItemKind::as_submenu)
                .ok_or_else(|| std::io::Error::other("missing macOS application menu"))?;
            let items = application.items()?;
            let quit = items
                .last()
                .and_then(MenuItemKind::as_predefined_menuitem)
                .ok_or_else(|| std::io::Error::other("missing macOS Quit item"))?;
            // Fail closed on changes to Tauri's default menu. Never leave two
            // handlers competing for the same shortcut.
            if quit.text()? != PredefinedMenuItem::quit(app, None)?.text()? {
                return Err(std::io::Error::other("unexpected macOS application menu").into());
            }
            application.remove(quit)?;
            application.append(&MenuItem::with_id(
                app,
                QUIT,
                "退出 RadishFlow",
                true,
                Some("CmdOrCtrl+Q"),
            )?)?;
            Ok(menu)
        })
        .on_menu_event(|app, event| {
            if event.id() == QUIT {
                app.exit(0);
            }
        })
}

pub fn run() {
    let smoke = cfg!(all(feature = "native-smoke", debug_assertions))
        && std::env::var("RADISHFLOW_NATIVE_SMOKE").as_deref() == Ok("1");
    let (tx, rx) = mpsc::channel();
    let trace = sampling::Trace::configured(smoke);
    let tracing = trace.is_some();
    let builder = tauri::Builder::default();
    let builder = if tracing {
        builder.channel_interceptor(|_, callback, index, body| {
            sampling::observe_body(callback.0, index, body)
        })
    } else {
        builder
    };
    #[cfg(target_os = "macos")]
    let builder = install_quit(builder);
    let app = builder
        .manage(Host {
            tx,
            page: AtomicU64::new(0),
            drained: AtomicBool::new(false),
            smoke,
            tracing,
        })
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            attach_workbench,
            workbench_command
        ])
        .setup(move |app| {
            let base = if smoke {
                None
            } else {
                Some(app.path().app_local_data_dir()?)
            };
            let copy = sample::prepare(base)?;
            let window =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("RadishFlow · 四组分闪蒸")
                    .inner_size(1280., 800.)
                    .min_inner_size(980., 650.)
                    .incognito(true)
                    .disable_drag_drop_handler()
                    .on_navigation(local_page)
                    .on_new_window(|_, _| NewWindowResponse::Deny)
                    .on_page_load(|window, event| {
                        if let Err(error) = page_event(window, event.event()) {
                            eprintln!("workbench handshake failed: {error}");
                        }
                    });
            #[cfg(all(feature = "native-smoke", debug_assertions))]
            let window =
                if smoke && std::env::var("RADISHFLOW_SMOKE_STAGE").as_deref() == Ok("workflow") {
                    window.inner_size(980., 650.)
                } else {
                    window
                };
            #[cfg(all(feature = "native-smoke", debug_assertions))]
            let window = window.on_document_title_changed(move |window, title| {
                if smoke && title.starts_with("rf-smoke:") {
                    eprintln!("[native-smoke] {title}");
                    if title.starts_with("rf-smoke:error") {
                        window
                            .state::<Host>()
                            .send(Message::StopSmoke)
                            .expect("stop failed native test");
                    } else if title == "rf-smoke:close" {
                        window.close().expect("request native close");
                    }
                }
            });
            let window = window.build()?;
            std::thread::Builder::new()
                .name("pr76-workbench".into())
                .spawn(move || session::run(window, rx, copy, trace))?;
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.state::<Host>().closing()
            {
                api.prevent_close();
            }
        })
        .build(tauri::generate_context!())
        .expect("create RadishFlow workbench");
    app.run(|app, event| {
        if let RunEvent::ExitRequested { api, .. } = event
            && app.state::<Host>().closing()
        {
            api.prevent_exit();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_bundled_page_can_navigate() {
        assert!(local_page(&"tauri://localhost/index.html".parse().unwrap()));
        for url in [
            "tauri://other/",
            "tauri://localhost/other",
            "https://localhost/",
            "file:///",
        ] {
            assert!(!local_page(&url.parse().unwrap()));
        }
    }
}
