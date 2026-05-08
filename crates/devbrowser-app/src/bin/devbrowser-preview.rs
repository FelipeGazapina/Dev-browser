use std::{
    collections::HashMap,
    fs,
    net::{TcpStream, ToSocketAddrs},
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

#[cfg(target_os = "macos")]
use tao::dpi::LogicalPosition as TaoLogicalPosition;
#[cfg(target_os = "macos")]
use tao::platform::macos::WindowBuilderExtMacOS;
use tao::{
    event::{ElementState, Event, MouseButton, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder, EventLoopProxy, EventLoopWindowTarget},
    window::{Window, WindowBuilder, WindowId},
};
#[cfg(any(target_os = "macos", target_os = "ios"))]
use wry::WebViewBuilderExtDarwin;
use wry::{
    dpi::{LogicalPosition, LogicalSize},
    http::Request,
    Rect, WebView, WebViewBuilder,
};

const DEFAULT_URL: &str = "https://www.google.com";
const SEARCH_URL: &str = "https://www.google.com/search?q=";
const TOOLBAR_HEIGHT: u32 = 88;
const OPTIONS_PANEL_WIDTH: u32 = 250;
const OPTIONS_PANEL_HEIGHT: u32 = 230;
const NORMAL_PROFILE_DATA_STORE_ID: [u8; 16] = [
    0x4d, 0x1f, 0x6a, 0x7c, 0x37, 0xa8, 0x45, 0x6d, 0x91, 0x22, 0xde, 0x0b, 0x7f, 0x18, 0x3c, 0x50,
];
const SAFARI_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.0 Safari/605.1.15";

enum UserEvent {
    Navigate(WindowId, String),
    Back(WindowId),
    Forward(WindowId),
    Reload(WindowId),
    SetOptionsMenuOpen(WindowId, Option<bool>),
    ClearSiteData(WindowId),
    DevTools(WindowId),
    NewTab(WindowId),
    SwitchTab(WindowId, u64),
    CloseTab(WindowId, u64),
    ShowDownloads(WindowId),
    HideDownloads(WindowId),
    OpenDownload(WindowId, u64),
    RevealDownload(WindowId, u64),
    DownloadStarted {
        window_id: WindowId,
        url: String,
        path: PathBuf,
    },
    DownloadFinished {
        window_id: WindowId,
        url: String,
        success: bool,
    },
    RequestNavigation(WindowId, u64, String),
    TabTitle(WindowId, u64, String),
    TabUrl(WindowId, u64, String),
    DragWindow(WindowId),
    Edit(WindowId, u64, EditCommand),
    ToolbarEdit(WindowId, EditCommand),
    WriteClipboard(String),
    NewWindow {
        incognito: bool,
    },
    Close(WindowId),
}

#[derive(Clone, Copy)]
enum EditCommand {
    Copy,
    Cut,
    Paste,
    SelectAll,
}

struct BrowserTab {
    id: u64,
    title: String,
    url: String,
    webview: WebView,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DownloadStatus {
    InProgress,
    Complete,
    Failed,
}

struct DownloadItem {
    id: u64,
    url: String,
    path: PathBuf,
    file_name: String,
    status: DownloadStatus,
}

impl DownloadStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::InProgress => "in-progress",
            Self::Complete => "complete",
            Self::Failed => "failed",
        }
    }
}

struct BrowserWindow {
    toolbar: WebView,
    options_panel: Option<WebView>,
    options_menu_open: bool,
    download_panel: Option<WebView>,
    downloads: Vec<DownloadItem>,
    tabs: Vec<BrowserTab>,
    active_tab_id: u64,
    next_tab_id: u64,
    next_download_id: u64,
    window: Window,
    incognito: bool,
}

impl BrowserWindow {
    fn resize(&self) -> wry::Result<()> {
        let size = self
            .window
            .inner_size()
            .to_logical::<u32>(self.window.scale_factor());
        let content_height = size.height.saturating_sub(TOOLBAR_HEIGHT);

        self.toolbar.set_bounds(Rect {
            position: LogicalPosition::new(0, 0).into(),
            size: LogicalSize::new(size.width, TOOLBAR_HEIGHT).into(),
        })?;
        if let Some(download_panel) = &self.download_panel {
            download_panel.set_bounds(Rect {
                position: LogicalPosition::new(0, 0).into(),
                size: LogicalSize::new(size.width, size.height).into(),
            })?;
        }
        if let Some(options_panel) = &self.options_panel {
            options_panel.set_bounds(Rect {
                position: options_panel_position(size.width).into(),
                size: LogicalSize::new(OPTIONS_PANEL_WIDTH, OPTIONS_PANEL_HEIGHT).into(),
            })?;
        }
        for tab in &self.tabs {
            tab.webview.set_bounds(Rect {
                position: LogicalPosition::new(0, TOOLBAR_HEIGHT).into(),
                size: LogicalSize::new(size.width, content_height).into(),
            })?;
        }

        Ok(())
    }

    fn set_options_menu_open(&mut self, is_open: bool) -> wry::Result<()> {
        self.options_menu_open = is_open;
        if let Some(options_panel) = &self.options_panel {
            let size = self
                .window
                .inner_size()
                .to_logical::<u32>(self.window.scale_factor());
            options_panel.set_bounds(Rect {
                position: options_panel_position(size.width).into(),
                size: LogicalSize::new(OPTIONS_PANEL_WIDTH, OPTIONS_PANEL_HEIGHT).into(),
            })?;
            options_panel.set_visible(is_open)?;
        }
        Ok(())
    }

    fn toggle_options_menu(&mut self) -> wry::Result<()> {
        self.set_options_menu_open(!self.options_menu_open)
    }

    fn navigate(&mut self, url: &str) -> wry::Result<()> {
        let normalized_url = normalize_url(url);
        self.navigate_tab(self.active_tab_id, &normalized_url)
    }

    fn back(&self) -> wry::Result<()> {
        if let Some(tab) = self.active_tab() {
            tab.webview.evaluate_script("window.history.back();")?;
        }
        Ok(())
    }

    fn forward(&self) -> wry::Result<()> {
        if let Some(tab) = self.active_tab() {
            tab.webview.evaluate_script("window.history.forward();")?;
        }
        Ok(())
    }

    fn navigate_tab(&mut self, tab_id: u64, url: &str) -> wry::Result<()> {
        let normalized_url = normalize_url(url);
        let is_reachable = can_attempt_navigation(&normalized_url);

        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
            tab.url = normalized_url.clone();
            tab.title = if is_reachable {
                tab_title_from_url(&normalized_url)
            } else {
                "Not Found".to_owned()
            };

            if is_reachable {
                tab.webview.load_url(&normalized_url)?;
            } else {
                tab.webview.load_html(&not_found_html(&normalized_url))?;
            }
        }

        if self.active_tab_id == tab_id {
            self.window
                .set_title(&format!("DevBrowser Preview - {normalized_url}"));
            self.sync_toolbar_url(&normalized_url)?;
        }

        self.sync_toolbar_tabs()
    }

    fn show_downloads(&self) -> wry::Result<()> {
        self.sync_download_panel()?;
        if let Some(download_panel) = &self.download_panel {
            download_panel.set_visible(true)?;
        }
        Ok(())
    }

    fn hide_downloads(&self) -> wry::Result<()> {
        if let Some(download_panel) = &self.download_panel {
            download_panel.set_visible(false)?;
        }
        Ok(())
    }

    fn start_download(&mut self, url: String, path: PathBuf) -> wry::Result<()> {
        let file_name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("download")
            .to_owned();
        let id = self.next_download_id;
        self.next_download_id += 1;

        self.downloads.push(DownloadItem {
            id,
            url,
            path,
            file_name,
            status: DownloadStatus::InProgress,
        });
        self.sync_download_panel()
    }

    fn finish_download(&mut self, url: &str, success: bool) -> wry::Result<()> {
        if let Some(download) =
            self.downloads.iter_mut().rev().find(|download| {
                download.url == url && download.status == DownloadStatus::InProgress
            })
        {
            download.status = if success {
                DownloadStatus::Complete
            } else {
                DownloadStatus::Failed
            };
        }
        self.sync_download_panel()
    }

    fn open_download(&self, download_id: u64) {
        let Some(download) = self.downloads.iter().find(|download| {
            download.id == download_id && download.status == DownloadStatus::Complete
        }) else {
            return;
        };

        let _ = Command::new("open").arg(&download.path).spawn();
    }

    fn reveal_download(&self, download_id: u64) {
        let Some(download) = self
            .downloads
            .iter()
            .find(|download| download.id == download_id)
        else {
            return;
        };

        #[cfg(target_os = "macos")]
        let _ = Command::new("open").arg("-R").arg(&download.path).spawn();

        #[cfg(not(target_os = "macos"))]
        if let Some(parent) = download.path.parent() {
            let _ = Command::new("open").arg(parent).spawn();
        }
    }

    fn reload(&self) -> wry::Result<()> {
        if let Some(tab) = self.active_tab() {
            tab.webview.reload()?;
        }
        Ok(())
    }

    fn clear_site_data(&self) -> wry::Result<()> {
        if let Some(tab) = self.active_tab() {
            delete_cookies_for_url(&tab.webview, &tab.url);
            tab.webview.evaluate_script(clear_site_storage_script())?;
            tab.webview.clear_all_browsing_data()?;
        }
        Ok(())
    }

    fn open_devtools(&self) {
        if let Some(tab) = self.active_tab() {
            tab.webview.open_devtools();
        }
    }

    fn handle_edit_command(
        &self,
        tab_id: u64,
        command: EditCommand,
        proxy: EventLoopProxy<UserEvent>,
    ) -> wry::Result<()> {
        let Some(tab) = self.tabs.iter().find(|tab| tab.id == tab_id) else {
            return Ok(());
        };

        match command {
            EditCommand::Copy => copy_selection(&tab.webview, proxy, false),
            EditCommand::Cut => copy_selection(&tab.webview, proxy, true),
            EditCommand::Paste => paste_clipboard(&tab.webview),
            EditCommand::SelectAll => tab
                .webview
                .evaluate_script("document.execCommand('selectAll');"),
        }
    }

    fn handle_toolbar_edit_command(
        &self,
        command: EditCommand,
        proxy: EventLoopProxy<UserEvent>,
    ) -> wry::Result<()> {
        match command {
            EditCommand::Copy => copy_selection(&self.toolbar, proxy, false),
            EditCommand::Cut => copy_selection(&self.toolbar, proxy, true),
            EditCommand::Paste => paste_clipboard(&self.toolbar),
            EditCommand::SelectAll => self
                .toolbar
                .evaluate_script("document.execCommand('selectAll');"),
        }
    }

    fn add_tab(&mut self, proxy: EventLoopProxy<UserEvent>, url: String) -> wry::Result<()> {
        let tab_id = self.next_tab_id;
        self.next_tab_id += 1;

        let initial_url = normalize_url(&url);
        let size = self
            .window
            .inner_size()
            .to_logical::<u32>(self.window.scale_factor());
        let is_first_tab = self.tabs.is_empty();

        if !is_first_tab {
            self.hide_active_tab()?;
        }

        let window_id = self.window.id();
        let title_proxy = proxy.clone();
        let navigation_proxy = proxy.clone();
        let load_proxy = proxy.clone();
        let download_started_proxy = proxy.clone();
        let download_finished_proxy = proxy.clone();
        let ipc_proxy = proxy;
        let mut webview_builder = WebViewBuilder::new()
            .with_bounds(Rect {
                position: LogicalPosition::new(0, TOOLBAR_HEIGHT).into(),
                size: LogicalSize::new(size.width, size.height.saturating_sub(TOOLBAR_HEIGHT))
                    .into(),
            })
            .with_devtools(true)
            .with_user_agent(SAFARI_USER_AGENT)
            .with_incognito(self.incognito)
            .with_visible(true)
            .with_initialization_script(location_tracking_script())
            .with_initialization_script(chrome_close_script())
            .with_initialization_script(edit_shortcuts_script())
            .with_ipc_handler(move |req: Request<String>| {
                if let Some(url) = req.body().strip_prefix("location:") {
                    let _ =
                        ipc_proxy.send_event(UserEvent::TabUrl(window_id, tab_id, url.to_owned()));
                } else if let Some(url) = req.body().strip_prefix("navigate:") {
                    let _ = ipc_proxy.send_event(UserEvent::RequestNavigation(
                        window_id,
                        tab_id,
                        url.to_owned(),
                    ));
                } else if let Some(command) = req.body().strip_prefix("edit:") {
                    if let Some(command) = parse_edit_command(command) {
                        let _ = ipc_proxy.send_event(UserEvent::Edit(window_id, tab_id, command));
                    }
                } else if req.body() == "chrome:close-options" {
                    let _ =
                        ipc_proxy.send_event(UserEvent::SetOptionsMenuOpen(window_id, Some(false)));
                }
            })
            .with_document_title_changed_handler(move |title| {
                let _ = title_proxy.send_event(UserEvent::TabTitle(window_id, tab_id, title));
            })
            .with_navigation_handler(move |url| {
                let _ = navigation_proxy.send_event(UserEvent::TabUrl(window_id, tab_id, url));
                true
            })
            .with_on_page_load_handler(move |_event, url| {
                let _ = load_proxy.send_event(UserEvent::TabUrl(window_id, tab_id, url));
            })
            .with_download_started_handler(move |url, path| {
                let destination = download_destination(&url);
                *path = destination.clone();
                let _ = download_started_proxy.send_event(UserEvent::DownloadStarted {
                    window_id,
                    url,
                    path: destination,
                });
                true
            })
            .with_download_completed_handler(move |url, _path, success| {
                let _ = download_finished_proxy.send_event(UserEvent::DownloadFinished {
                    window_id,
                    url,
                    success,
                });
            });
        if !self.incognito {
            webview_builder = with_normal_profile_data_store(webview_builder);
        }
        let webview = webview_builder.build_as_child(&self.window)?;
        if !self.incognito {
            restore_normal_profile_cookies(&webview);
        }
        let is_reachable = can_attempt_navigation(&initial_url);
        if is_reachable {
            webview.load_url(&initial_url)?;
        } else {
            webview.load_html(&not_found_html(&initial_url))?;
        }

        self.tabs.push(BrowserTab {
            id: tab_id,
            title: if is_reachable {
                tab_title_from_url(&initial_url)
            } else {
                "Not Found".to_owned()
            },
            url: initial_url.clone(),
            webview,
        });
        self.active_tab_id = tab_id;
        self.sync_toolbar_url(&initial_url)?;
        self.sync_toolbar_tabs()
    }

    fn persist_profile_data(&self) {
        if self.incognito {
            return;
        }

        if let Some(tab) = self.active_tab() {
            persist_normal_profile_cookies(&tab.webview);
        }
    }

    fn switch_tab(&mut self, tab_id: u64) -> wry::Result<()> {
        if self.active_tab_id == tab_id || !self.tabs.iter().any(|tab| tab.id == tab_id) {
            return Ok(());
        }

        self.hide_active_tab()?;
        self.active_tab_id = tab_id;

        if let Some(tab) = self.active_tab() {
            tab.webview.set_visible(true)?;
            self.window
                .set_title(&format!("DevBrowser Preview - {}", tab.url));
            self.sync_toolbar_url(&tab.url)?;
        }

        self.sync_toolbar_tabs()
    }

    fn close_tab(&mut self, tab_id: u64) -> wry::Result<bool> {
        if self.tabs.len() <= 1 {
            return Ok(true);
        }

        let Some(index) = self.tabs.iter().position(|tab| tab.id == tab_id) else {
            return Ok(false);
        };
        let closing_active_tab = self.active_tab_id == tab_id;
        self.tabs.remove(index);

        if closing_active_tab {
            let next_index = index.saturating_sub(1).min(self.tabs.len() - 1);
            self.active_tab_id = self.tabs[next_index].id;
            self.tabs[next_index].webview.set_visible(true)?;
            self.sync_toolbar_url(&self.tabs[next_index].url)?;
        }

        self.sync_toolbar_tabs()?;
        Ok(false)
    }

    fn update_tab_title(&mut self, tab_id: u64, title: String) -> wry::Result<()> {
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
            if !title.trim().is_empty() {
                tab.title = title;
            }
        }
        self.sync_toolbar_tabs()
    }

    fn update_tab_url(&mut self, tab_id: u64, url: String) -> wry::Result<()> {
        let is_active = self.active_tab_id == tab_id;
        let mut existing_not_found_url = None;
        if let Some(tab) = self.tabs.iter_mut().find(|tab| tab.id == tab_id) {
            if url == "about:blank" && tab.title == "Not Found" {
                existing_not_found_url = Some(tab.url.clone());
            } else {
                tab.url = url.clone();
                if tab.title.starts_with("Tab ") || tab.title == "New Tab" {
                    tab.title = tab_title_from_url(&url);
                }
            }
        }
        if let Some(existing_url) = existing_not_found_url {
            if is_active {
                self.sync_toolbar_url(&existing_url)?;
            }
            return self.sync_toolbar_tabs();
        }
        if is_active {
            self.sync_toolbar_url(&url)?;
        }
        self.sync_toolbar_tabs()
    }

    fn sync_toolbar_url(&self, url: &str) -> wry::Result<()> {
        self.toolbar.evaluate_script(&format!(
            "window.setCurrentUrl({});",
            js_string_literal(url)
        ))
    }

    fn sync_toolbar_tabs(&self) -> wry::Result<()> {
        let tabs = self
            .tabs
            .iter()
            .map(|tab| {
                format!(
                    "{{id:{},title:{},url:{},active:{}}}",
                    tab.id,
                    js_string_literal(&tab.title),
                    js_string_literal(&tab.url),
                    tab.id == self.active_tab_id
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        self.toolbar
            .evaluate_script(&format!("window.setTabs([{}]);", tabs))
    }

    fn sync_download_panel(&self) -> wry::Result<()> {
        let downloads = self
            .downloads
            .iter()
            .map(|download| {
                format!(
                    "{{id:{},fileName:{},url:{},path:{},status:{}}}",
                    download.id,
                    js_string_literal(&download.file_name),
                    js_string_literal(&download.url),
                    js_string_literal(&download.path.to_string_lossy()),
                    js_string_literal(download.status.as_str())
                )
            })
            .collect::<Vec<_>>()
            .join(",");

        if let Some(download_panel) = &self.download_panel {
            download_panel.evaluate_script(&format!("window.setDownloads([{}]);", downloads))?;
        }

        Ok(())
    }

    fn active_tab(&self) -> Option<&BrowserTab> {
        self.tabs.iter().find(|tab| tab.id == self.active_tab_id)
    }

    fn hide_active_tab(&self) -> wry::Result<()> {
        if let Some(tab) = self.active_tab() {
            tab.webview.set_visible(false)?;
        }
        Ok(())
    }
}

fn main() -> wry::Result<()> {
    let incognito = std::env::args().any(|arg| arg == "--incognito");
    let url = std::env::args()
        .find_map(|arg| arg.strip_prefix("--url=").map(ToOwned::to_owned))
        .unwrap_or_else(|| DEFAULT_URL.to_owned());

    let event_loop = EventLoopBuilder::<UserEvent>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    let mut windows = HashMap::new();

    let browser_window = create_browser_window(&event_loop, proxy.clone(), url, incognito)?;
    windows.insert(browser_window.window.id(), browser_window);

    event_loop.run(move |event, target, control_flow| {
        *control_flow = ControlFlow::Wait;

        match event {
            Event::WindowEvent {
                window_id,
                event: WindowEvent::CloseRequested,
                ..
            } => close_window(window_id, &mut windows, control_flow),
            Event::WindowEvent {
                window_id,
                event: WindowEvent::Resized(_),
                ..
            } => {
                if let Some(browser_window) = windows.get(&window_id) {
                    let _ = browser_window.resize();
                }
            }
            Event::WindowEvent {
                window_id,
                event:
                    WindowEvent::MouseInput {
                        state: ElementState::Pressed,
                        button: MouseButton::Left,
                        ..
                    },
                ..
            } => {
                if let Some(browser_window) = windows.get_mut(&window_id) {
                    if browser_window.options_menu_open {
                        let _ = browser_window.set_options_menu_open(false);
                    }
                }
            }
            Event::UserEvent(UserEvent::Navigate(window_id, url)) => {
                if let Some(browser_window) = windows.get_mut(&window_id) {
                    let _ = browser_window.navigate(&url);
                }
            }
            Event::UserEvent(UserEvent::Back(window_id)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    let _ = browser_window.back();
                }
            }
            Event::UserEvent(UserEvent::Forward(window_id)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    let _ = browser_window.forward();
                }
            }
            Event::UserEvent(UserEvent::Reload(window_id)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    let _ = browser_window.reload();
                }
            }
            Event::UserEvent(UserEvent::SetOptionsMenuOpen(window_id, is_open)) => {
                if let Some(browser_window) = windows.get_mut(&window_id) {
                    let result = match is_open {
                        Some(is_open) => browser_window.set_options_menu_open(is_open),
                        None => browser_window.toggle_options_menu(),
                    };
                    let _ = result;
                }
            }
            Event::UserEvent(UserEvent::ClearSiteData(window_id)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    let _ = browser_window.clear_site_data();
                }
            }
            Event::UserEvent(UserEvent::DevTools(window_id)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    browser_window.open_devtools();
                }
            }
            Event::UserEvent(UserEvent::NewTab(window_id)) => {
                if let Some(browser_window) = windows.get_mut(&window_id) {
                    let _ = browser_window.add_tab(proxy.clone(), DEFAULT_URL.to_owned());
                }
            }
            Event::UserEvent(UserEvent::SwitchTab(window_id, tab_id)) => {
                if let Some(browser_window) = windows.get_mut(&window_id) {
                    let _ = browser_window.switch_tab(tab_id);
                }
            }
            Event::UserEvent(UserEvent::CloseTab(window_id, tab_id)) => {
                if let Some(browser_window) = windows.get_mut(&window_id) {
                    if matches!(browser_window.close_tab(tab_id), Ok(true)) {
                        close_window(window_id, &mut windows, control_flow);
                    }
                }
            }
            Event::UserEvent(UserEvent::ShowDownloads(window_id)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    let _ = browser_window.show_downloads();
                }
            }
            Event::UserEvent(UserEvent::HideDownloads(window_id)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    let _ = browser_window.hide_downloads();
                }
            }
            Event::UserEvent(UserEvent::OpenDownload(window_id, download_id)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    browser_window.open_download(download_id);
                }
            }
            Event::UserEvent(UserEvent::RevealDownload(window_id, download_id)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    browser_window.reveal_download(download_id);
                }
            }
            Event::UserEvent(UserEvent::DownloadStarted {
                window_id,
                url,
                path,
            }) => {
                if let Some(browser_window) = windows.get_mut(&window_id) {
                    let _ = browser_window.start_download(url, path);
                }
            }
            Event::UserEvent(UserEvent::DownloadFinished {
                window_id,
                url,
                success,
            }) => {
                if let Some(browser_window) = windows.get_mut(&window_id) {
                    let _ = browser_window.finish_download(&url, success);
                }
            }
            Event::UserEvent(UserEvent::RequestNavigation(window_id, tab_id, url)) => {
                if let Some(browser_window) = windows.get_mut(&window_id) {
                    let _ = browser_window.navigate_tab(tab_id, &url);
                }
            }
            Event::UserEvent(UserEvent::TabTitle(window_id, tab_id, title)) => {
                if let Some(browser_window) = windows.get_mut(&window_id) {
                    let _ = browser_window.update_tab_title(tab_id, title);
                    browser_window.persist_profile_data();
                }
            }
            Event::UserEvent(UserEvent::TabUrl(window_id, tab_id, url)) => {
                if let Some(browser_window) = windows.get_mut(&window_id) {
                    let _ = browser_window.update_tab_url(tab_id, url);
                    browser_window.persist_profile_data();
                }
            }
            Event::UserEvent(UserEvent::DragWindow(window_id)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    let _ = browser_window.window.drag_window();
                }
            }
            Event::UserEvent(UserEvent::Edit(window_id, tab_id, command)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    let _ = browser_window.handle_edit_command(tab_id, command, proxy.clone());
                }
            }
            Event::UserEvent(UserEvent::ToolbarEdit(window_id, command)) => {
                if let Some(browser_window) = windows.get(&window_id) {
                    let _ = browser_window.handle_toolbar_edit_command(command, proxy.clone());
                }
            }
            Event::UserEvent(UserEvent::WriteClipboard(text)) => {
                if !text.is_empty() {
                    if let Ok(mut clipboard) = arboard::Clipboard::new() {
                        let _ = clipboard.set_text(text);
                    }
                }
            }
            Event::UserEvent(UserEvent::NewWindow { incognito }) => {
                if let Ok(browser_window) =
                    create_browser_window(target, proxy.clone(), DEFAULT_URL.to_owned(), incognito)
                {
                    windows.insert(browser_window.window.id(), browser_window);
                }
            }
            Event::UserEvent(UserEvent::Close(window_id)) => {
                close_window(window_id, &mut windows, control_flow);
            }
            _ => {}
        }
    });
}

fn close_window(
    window_id: WindowId,
    windows: &mut HashMap<WindowId, BrowserWindow>,
    control_flow: &mut ControlFlow,
) {
    if let Some(browser_window) = windows.get(&window_id) {
        browser_window.persist_profile_data();
    }

    windows.remove(&window_id);

    if windows.is_empty() {
        *control_flow = ControlFlow::Exit;
        std::process::exit(0);
    }
}

fn create_browser_window(
    target: &EventLoopWindowTarget<UserEvent>,
    proxy: EventLoopProxy<UserEvent>,
    url: String,
    incognito: bool,
) -> wry::Result<BrowserWindow> {
    let initial_url = normalize_url(&url);
    let mode = if incognito { "Isolated" } else { "Normal" };
    let title = format!("DevBrowser Preview - {mode}");

    let window = configure_window_chrome(
        WindowBuilder::new()
            .with_title(title)
            .with_inner_size(LogicalSize::new(1180.0, 780.0)),
    )
    .build(target)
    .expect("failed to create preview window");

    let window_id = window.id();
    let ipc_proxy = proxy.clone();
    let ipc_handler = move |req: Request<String>| {
        if let Some(event) = parse_ipc_message(window_id, req.body()) {
            let _ = ipc_proxy.send_event(event);
        } else if let Some(command) = req.body().strip_prefix("toolbar-edit:") {
            if let Some(command) = parse_edit_command(command) {
                let _ = ipc_proxy.send_event(UserEvent::ToolbarEdit(window_id, command));
            }
        }
    };

    let toolbar = WebViewBuilder::new()
        .with_bounds(Rect {
            position: LogicalPosition::new(0, 0).into(),
            size: LogicalSize::new(
                window
                    .inner_size()
                    .to_logical::<u32>(window.scale_factor())
                    .width,
                TOOLBAR_HEIGHT,
            )
            .into(),
        })
        .with_html(toolbar_html(&initial_url, mode))
        .with_transparent(true)
        .with_ipc_handler(ipc_handler)
        .build_as_child(&window)?;

    let mut browser_window = BrowserWindow {
        toolbar,
        options_panel: None,
        options_menu_open: false,
        download_panel: None,
        downloads: Vec::new(),
        tabs: Vec::new(),
        active_tab_id: 0,
        next_tab_id: 1,
        next_download_id: 1,
        window,
        incognito,
    };
    browser_window.add_tab(proxy.clone(), initial_url)?;
    browser_window.download_panel = Some(create_download_panel(
        &browser_window.window,
        window_id,
        proxy.clone(),
    )?);
    browser_window.options_panel = Some(create_options_panel(
        &browser_window.window,
        window_id,
        proxy.clone(),
    )?);

    Ok(browser_window)
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn with_normal_profile_data_store(builder: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    builder.with_data_store_identifier(NORMAL_PROFILE_DATA_STORE_ID)
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn with_normal_profile_data_store(builder: WebViewBuilder<'_>) -> WebViewBuilder<'_> {
    builder
}

fn normal_profile_dir() -> PathBuf {
    let mut directory = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);

    #[cfg(target_os = "macos")]
    directory.extend([
        "Library",
        "Application Support",
        "DevBrowserPreview",
        "Normal",
    ]);

    #[cfg(not(target_os = "macos"))]
    directory.extend([".devbrowser-preview", "normal"]);

    directory
}

fn normal_profile_cookies_path() -> PathBuf {
    normal_profile_dir().join("cookies.json")
}

fn restore_normal_profile_cookies(webview: &WebView) {
    let Ok(raw) = fs::read_to_string(normal_profile_cookies_path()) else {
        return;
    };
    let Ok(cookies) = serde_json::from_str::<Vec<String>>(&raw) else {
        return;
    };

    for raw_cookie in cookies {
        let Ok(cookie) = cookie::Cookie::parse(raw_cookie) else {
            continue;
        };
        let _ = webview.set_cookie(&cookie);
    }
}

fn persist_normal_profile_cookies(webview: &WebView) {
    let Ok(cookies) = webview.cookies() else {
        return;
    };

    let serialized = cookies
        .into_iter()
        .filter(|cookie| !cookie.name().trim().is_empty())
        .map(|cookie| cookie.to_string())
        .collect::<Vec<_>>();

    let directory = normal_profile_dir();
    let _ = fs::create_dir_all(&directory);

    if let Ok(raw) = serde_json::to_string_pretty(&serialized) {
        let _ = fs::write(directory.join("cookies.json"), raw);
    }
}

fn create_download_panel(
    window: &Window,
    window_id: WindowId,
    proxy: EventLoopProxy<UserEvent>,
) -> wry::Result<WebView> {
    let size = window.inner_size().to_logical::<u32>(window.scale_factor());

    WebViewBuilder::new()
        .with_bounds(Rect {
            position: LogicalPosition::new(0, 0).into(),
            size: LogicalSize::new(size.width, size.height).into(),
        })
        .with_html(download_panel_html())
        .with_transparent(true)
        .with_visible(false)
        .with_ipc_handler(move |req: Request<String>| {
            if let Some(event) = parse_ipc_message(window_id, req.body()) {
                let _ = proxy.send_event(event);
            }
        })
        .build_as_child(window)
}

fn create_options_panel(
    window: &Window,
    window_id: WindowId,
    proxy: EventLoopProxy<UserEvent>,
) -> wry::Result<WebView> {
    let size = window.inner_size().to_logical::<u32>(window.scale_factor());

    WebViewBuilder::new()
        .with_bounds(Rect {
            position: options_panel_position(size.width).into(),
            size: LogicalSize::new(OPTIONS_PANEL_WIDTH, OPTIONS_PANEL_HEIGHT).into(),
        })
        .with_html(options_panel_html())
        .with_background_color((0, 0, 0, 0))
        .with_visible(false)
        .with_ipc_handler(move |req: Request<String>| {
            if let Some(event) = parse_ipc_message(window_id, req.body()) {
                let _ = proxy.send_event(event);
            }
        })
        .build_as_child(window)
}

fn options_panel_position(window_width: u32) -> LogicalPosition<u32> {
    LogicalPosition::new(window_width.saturating_sub(OPTIONS_PANEL_WIDTH + 10), 47)
}

#[cfg(target_os = "macos")]
fn configure_window_chrome(builder: WindowBuilder) -> WindowBuilder {
    builder
        .with_titlebar_transparent(true)
        .with_title_hidden(true)
        .with_fullsize_content_view(true)
        .with_traffic_light_inset(TaoLogicalPosition::new(14.0, 14.0))
}

#[cfg(not(target_os = "macos"))]
fn configure_window_chrome(builder: WindowBuilder) -> WindowBuilder {
    builder
}

fn parse_ipc_message(window_id: WindowId, message: &str) -> Option<UserEvent> {
    let (command, value) = message.split_once(':').unwrap_or((message, ""));

    match command {
        "navigate" => Some(UserEvent::Navigate(window_id, value.to_owned())),
        "back" => Some(UserEvent::Back(window_id)),
        "forward" => Some(UserEvent::Forward(window_id)),
        "reload" => Some(UserEvent::Reload(window_id)),
        "options-menu" => Some(UserEvent::SetOptionsMenuOpen(
            window_id,
            match value {
                "open" => Some(true),
                "closed" => Some(false),
                "toggle" => None,
                _ => return None,
            },
        )),
        "clear-site-data" => Some(UserEvent::ClearSiteData(window_id)),
        "devtools" => Some(UserEvent::DevTools(window_id)),
        "new-tab" => Some(UserEvent::NewTab(window_id)),
        "show-downloads" => Some(UserEvent::ShowDownloads(window_id)),
        "hide-downloads" => Some(UserEvent::HideDownloads(window_id)),
        "open-download" => value
            .parse()
            .ok()
            .map(|download_id| UserEvent::OpenDownload(window_id, download_id)),
        "reveal-download" => value
            .parse()
            .ok()
            .map(|download_id| UserEvent::RevealDownload(window_id, download_id)),
        "switch-tab" => value
            .parse()
            .ok()
            .map(|tab_id| UserEvent::SwitchTab(window_id, tab_id)),
        "close-tab" => value
            .parse()
            .ok()
            .map(|tab_id| UserEvent::CloseTab(window_id, tab_id)),
        "drag-window" => Some(UserEvent::DragWindow(window_id)),
        "new-normal" => Some(UserEvent::NewWindow { incognito: false }),
        "new-isolated" => Some(UserEvent::NewWindow { incognito: true }),
        "close" => Some(UserEvent::Close(window_id)),
        _ => None,
    }
}

fn normalize_url(raw_url: &str) -> String {
    let trimmed = raw_url.trim();

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        trimmed.to_owned()
    } else if trimmed.is_empty() {
        DEFAULT_URL.to_owned()
    } else if looks_like_site_address(trimmed) {
        format!("{}://{trimmed}", default_scheme_for_address(trimmed))
    } else if has_url_scheme(trimmed) {
        trimmed.to_owned()
    } else {
        format!("{SEARCH_URL}{}", url_encode_query(trimmed))
    }
}

fn looks_like_site_address(value: &str) -> bool {
    if value.contains(char::is_whitespace) {
        return false;
    }

    let authority = address_authority(value);
    let host = address_host(value);

    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }

    if host.parse::<std::net::IpAddr>().is_ok() {
        return true;
    }

    if authority.split_once(':').is_some_and(|(host, port)| {
        !host.is_empty() && port.chars().all(|character| character.is_ascii_digit())
    }) {
        return true;
    }

    host.contains('.') && !host.starts_with('.') && !host.ends_with('.')
}

fn default_scheme_for_address(value: &str) -> &'static str {
    if is_local_address(value) {
        "http"
    } else {
        "https"
    }
}

fn is_local_address(value: &str) -> bool {
    let host = address_host(value);

    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }

    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(address)) => {
            address.is_loopback() || address.is_private() || address.is_link_local()
        }
        Ok(std::net::IpAddr::V6(address)) => address.is_loopback() || address.is_unique_local(),
        Err(_) => false,
    }
}

fn address_authority(value: &str) -> &str {
    value.split(['/', '?', '#']).next().unwrap_or(value)
}

fn address_host(value: &str) -> &str {
    let authority = address_authority(value);
    authority
        .strip_prefix('[')
        .and_then(|value| value.split_once(']').map(|(host, _)| host))
        .unwrap_or_else(|| {
            authority
                .split_once(':')
                .map_or(authority, |(host, _)| host)
        })
}

fn url_encode_query(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (byte as char).to_string()
            }
            b' ' => "+".to_owned(),
            _ => format!("%{byte:02X}"),
        })
        .collect()
}

fn has_url_scheme(value: &str) -> bool {
    let Some((scheme, _)) = value.split_once(':') else {
        return false;
    };

    !scheme.is_empty()
        && scheme.chars().all(|character| {
            character.is_ascii_alphanumeric() || matches!(character, '+' | '-' | '.')
        })
}

fn can_attempt_navigation(url: &str) -> bool {
    let Some((scheme, rest)) = url.split_once("://") else {
        return true;
    };
    if !matches!(scheme, "http" | "https") {
        return true;
    }

    let Some((host, port)) = parse_host_port(scheme, rest) else {
        return false;
    };

    let Ok(addresses) = (host.as_str(), port).to_socket_addrs() else {
        return false;
    };

    addresses
        .take(4)
        .any(|address| TcpStream::connect_timeout(&address, Duration::from_millis(1600)).is_ok())
}

fn parse_host_port(scheme: &str, rest: &str) -> Option<(String, u16)> {
    let authority = rest.split(['/', '?', '#']).next()?.trim();
    if authority.is_empty() {
        return None;
    }

    if let Some(host_end) = authority
        .strip_prefix('[')
        .and_then(|value| value.find(']'))
    {
        let host = authority[1..=host_end].to_owned();
        let port = authority
            .get(host_end + 2..)
            .and_then(|value| value.parse().ok())
            .unwrap_or_else(|| default_port(scheme));
        return Some((host, port));
    }

    let mut parts = authority.rsplitn(2, ':');
    let last = parts.next()?;
    let host_or_port = parts.next();

    match host_or_port {
        Some(host) if last.chars().all(|character| character.is_ascii_digit()) => {
            Some((host.to_owned(), last.parse().ok()?))
        }
        _ => Some((authority.to_owned(), default_port(scheme))),
    }
}

fn default_port(scheme: &str) -> u16 {
    if scheme == "http" {
        80
    } else {
        443
    }
}

fn download_destination(url: &str) -> PathBuf {
    let mut directory = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    directory.push("Downloads");
    directory.push("DevBrowser");
    let _ = fs::create_dir_all(&directory);

    let mut file_name = url
        .split(['?', '#'])
        .next()
        .and_then(|value| value.rsplit('/').next())
        .filter(|value| !value.trim().is_empty())
        .map(sanitize_file_name)
        .unwrap_or_else(|| "download".to_owned());

    if file_name == "." || file_name == ".." {
        file_name = "download".to_owned();
    }

    let mut candidate = directory.join(&file_name);
    if candidate.exists() {
        let suffix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_millis())
            .unwrap_or(0);
        let path = Path::new(&file_name);
        let stem = path
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("download");
        let extension = path.extension().and_then(|value| value.to_str());
        let unique_name = match extension {
            Some(extension) => format!("{stem}-{suffix}.{extension}"),
            None => format!("{stem}-{suffix}"),
        };
        candidate = directory.join(unique_name);
    }

    candidate
}

fn sanitize_file_name(value: &str) -> String {
    let sanitized = value
        .chars()
        .map(|character| match character {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '-',
            character if character.is_control() => '-',
            character => character,
        })
        .collect::<String>();

    sanitized.trim_matches(['.', ' ']).to_owned()
}

fn tab_title_from_url(url: &str) -> String {
    let without_scheme = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(url);
    let host = without_scheme.split('/').next().unwrap_or("New Tab");

    if host.is_empty() {
        "New Tab".to_owned()
    } else {
        host.to_owned()
    }
}

fn location_tracking_script() -> &'static str {
    r#"
(() => {
  if (window.__devbrowserLocationTrackerInstalled) return;
  window.__devbrowserLocationTrackerInstalled = true;

  let lastHref = "";
  const publish = () => {
    const href = window.location.href;
    if (href && href !== lastHref) {
      lastHref = href;
      window.ipc.postMessage(`location:${href}`);
    }
  };

  window.addEventListener("popstate", publish);
  window.addEventListener("hashchange", publish);
  window.addEventListener("pageshow", publish);
  document.addEventListener("readystatechange", publish);
  setInterval(publish, 250);
  publish();
})();
"#
}

fn not_found_html(url: &str) -> String {
    let escaped_url = html_escape(url);
    let js_url = js_string_literal(url);
    let home_url = js_string_literal(DEFAULT_URL);

    format!(
        r#"<!doctype html>
<html>
<head>
  <meta charset="utf-8">
  <meta name="color-scheme" content="dark">
  <style>
    :root {{
      --accent: #F26B38;
      --bg: #101214;
      --border: #2A3034;
      --muted: #9EA4A8;
      --surface: #181C1F;
      --surface-2: #20262A;
      --text: #F4F1EA;
    }}
    * {{ box-sizing: border-box; }}
    html, body {{ margin: 0; min-height: 100%; }}
    body {{
      display: grid;
      place-items: center;
      padding: 40px 24px;
      color: var(--text);
      background:
        radial-gradient(circle at 50% -10%, rgba(242, 107, 56, 0.12), transparent 34%),
        var(--bg);
      font: 14px Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    }}
    main {{
      width: min(560px, 100%);
      padding: 28px;
      border: 1px solid var(--border);
      border-radius: 10px;
      background: color-mix(in srgb, var(--surface) 86%, transparent);
      box-shadow: 0 24px 70px rgba(0, 0, 0, 0.28);
    }}
    .mark {{
      display: grid;
      place-items: center;
      width: 40px;
      height: 40px;
      margin-bottom: 22px;
      border: 1px solid color-mix(in srgb, var(--accent) 38%, var(--border));
      border-radius: 10px;
      color: var(--accent);
      background: rgba(242, 107, 56, 0.08);
    }}
    .mark svg {{
      width: 21px;
      height: 21px;
      stroke: currentColor;
      stroke-width: 2;
      stroke-linecap: round;
      stroke-linejoin: round;
      fill: none;
    }}
    h1 {{
      margin: 0;
      font-size: 22px;
      line-height: 1.2;
      letter-spacing: 0;
    }}
    p {{
      margin: 12px 0 0;
      color: var(--muted);
      line-height: 1.55;
    }}
    code {{
      display: block;
      margin-top: 18px;
      padding: 12px;
      overflow: hidden;
      border: 1px solid var(--border);
      border-radius: 8px;
      color: var(--text);
      background: var(--bg);
      font: 700 12px "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, monospace;
      text-overflow: ellipsis;
      white-space: nowrap;
    }}
    .actions {{
      display: flex;
      flex-wrap: wrap;
      gap: 10px;
      margin-top: 22px;
    }}
    button {{
      height: 34px;
      border: 1px solid var(--border);
      border-radius: 8px;
      padding: 0 12px;
      color: var(--text);
      background: var(--surface-2);
      font: 800 12px Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    }}
    button.primary {{
      border-color: var(--accent);
      color: #160B06;
      background: var(--accent);
    }}
  </style>
</head>
<body>
  <main>
    <div class="mark" aria-hidden="true">
      <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/><path d="M12 8v5"/><path d="M12 16h.01"/></svg>
    </div>
    <h1>Pagina nao encontrada</h1>
    <p>O DevBrowser nao conseguiu encontrar uma resposta para este dominio. Verifique o endereco ou tente novamente em alguns instantes.</p>
    <code>{escaped_url}</code>
    <div class="actions">
      <button class="primary" id="retry">Tentar novamente</button>
      <button id="home">Abrir teste local</button>
    </div>
  </main>
  <script>
    window.ipc.postMessage('location:' + {js_url});
    document.getElementById('retry').onclick = () => window.ipc.postMessage('navigate:' + {js_url});
    document.getElementById('home').onclick = () => window.ipc.postMessage('navigate:' + {home_url});
  </script>
</body>
</html>"#
    )
}

fn toolbar_html(url: &str, mode: &str) -> String {
    TOOLBAR_HTML
        .replace("__URL__", &html_escape(url))
        .replace("__MODE__", &html_escape(mode))
}

fn download_panel_html() -> &'static str {
    DOWNLOAD_PANEL_HTML
}

fn options_panel_html() -> &'static str {
    OPTIONS_PANEL_HTML
}

fn html_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('"', "&quot;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn js_string_literal(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('\'', "\\'")
        .replace('\n', "\\n")
        .replace('\r', "\\r");
    format!("'{escaped}'")
}

fn parse_edit_command(command: &str) -> Option<EditCommand> {
    match command {
        "copy" => Some(EditCommand::Copy),
        "cut" => Some(EditCommand::Cut),
        "paste" => Some(EditCommand::Paste),
        "select-all" => Some(EditCommand::SelectAll),
        _ => None,
    }
}

fn copy_selection(
    webview: &WebView,
    proxy: EventLoopProxy<UserEvent>,
    should_cut: bool,
) -> wry::Result<()> {
    let script = r#"
(() => {
  const active = document.activeElement;
  if (active && (active.tagName === 'INPUT' || active.tagName === 'TEXTAREA')) {
    const start = active.selectionStart ?? 0;
    const end = active.selectionEnd ?? 0;
    return active.value.slice(start, end);
  }
  return String(window.getSelection ? window.getSelection() : '');
})();
"#;

    webview.evaluate_script_with_callback(script, move |result| {
        if let Ok(text) = serde_json::from_str::<String>(&result) {
            let _ = proxy.send_event(UserEvent::WriteClipboard(text));
        }
    })?;

    if should_cut {
        webview.evaluate_script("document.execCommand('delete');")?;
    }

    Ok(())
}

fn paste_clipboard(webview: &WebView) -> wry::Result<()> {
    let Ok(mut clipboard) = arboard::Clipboard::new() else {
        return Ok(());
    };
    let Ok(text) = clipboard.get_text() else {
        return Ok(());
    };
    let text = js_string_literal(&text);
    webview.evaluate_script(&format!(
        r#"
(() => {{
  const text = {text};
  const active = document.activeElement;
  if (active && (active.tagName === 'INPUT' || active.tagName === 'TEXTAREA')) {{
    const start = active.selectionStart ?? active.value.length;
    const end = active.selectionEnd ?? active.value.length;
    active.setRangeText(text, start, end, 'end');
    active.dispatchEvent(new InputEvent('input', {{ inputType: 'insertText', data: text, bubbles: true }}));
    active.dispatchEvent(new Event('change', {{ bubbles: true }}));
    return true;
  }}
  return document.execCommand('insertText', false, text);
}})();
"#
    ))
}

fn delete_cookies_for_url(webview: &WebView, url: &str) {
    let Ok(cookies) = webview.cookies_for_url(url) else {
        return;
    };

    for cookie in cookies {
        let _ = webview.delete_cookie(&cookie);
    }
}

fn clear_site_storage_script() -> &'static str {
    r#"
(async () => {
  const settle = (task) => Promise.resolve(task).catch(() => undefined);
  const tasks = [];

  try { window.localStorage?.clear(); } catch (_) {}
  try { window.sessionStorage?.clear(); } catch (_) {}

  try {
    const host = window.location.hostname;
    const names = document.cookie
      .split(";")
      .map((item) => item.split("=")[0]?.trim())
      .filter(Boolean);
    const domains = host
      ? host.split(".").map((_, index, parts) => parts.slice(index).join(".")).filter(Boolean)
      : [];

    for (const name of names) {
      const expired = `${name}=; expires=Thu, 01 Jan 1970 00:00:00 GMT; max-age=0; path=/`;
      document.cookie = expired;
      for (const domain of domains) {
        document.cookie = `${expired}; domain=${domain}`;
        document.cookie = `${expired}; domain=.${domain}`;
      }
    }
  } catch (_) {}

  if (window.caches?.keys) {
    tasks.push(settle(
      window.caches.keys().then((keys) => Promise.all(keys.map((key) => window.caches.delete(key))))
    ));
  }

  if (window.indexedDB?.databases) {
    tasks.push(settle(
      window.indexedDB.databases().then((databases) => Promise.all(
        databases
          .map((database) => database?.name)
          .filter(Boolean)
          .map((name) => new Promise((resolve) => {
            const request = window.indexedDB.deleteDatabase(name);
            request.onsuccess = request.onerror = request.onblocked = () => resolve(undefined);
          }))
      ))
    ));
  }

  if (navigator.serviceWorker?.getRegistrations) {
    tasks.push(settle(
      navigator.serviceWorker.getRegistrations().then((registrations) =>
        Promise.all(registrations.map((registration) => registration.unregister()))
      )
    ));
  }

  await Promise.allSettled(tasks);
  window.setTimeout(() => window.location.reload(), 150);
})();
"#
}

fn edit_shortcuts_script() -> &'static str {
    r#"
(() => {
  if (window.__devbrowserEditShortcutsInstalled) return;
  window.__devbrowserEditShortcutsInstalled = true;

  window.addEventListener("keydown", (event) => {
    if (event.defaultPrevented) return;
    if (!event.metaKey || event.ctrlKey || event.altKey) return;
    const key = event.key.toLowerCase();
    const commands = {
      c: "copy",
      x: "cut",
      v: "paste",
      a: "select-all"
    };
    const command = commands[key];
    if (!command) return;
    event.preventDefault();
    window.ipc.postMessage(`edit:${command}`);
  });
})();
"#
}

fn chrome_close_script() -> &'static str {
    r#"
(() => {
  if (window.__devbrowserChromeCloseInstalled) return;
  window.__devbrowserChromeCloseInstalled = true;

  window.addEventListener("pointerdown", () => {
    window.ipc.postMessage("chrome:close-options");
  }, true);
})();
"#
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_localhost_with_port_and_path_as_http_url() {
        assert_eq!(
            normalize_url("localhost:3000/sign-in"),
            "http://localhost:3000/sign-in"
        );
    }

    #[test]
    fn normalizes_loopback_ip_with_port_and_path_as_http_url() {
        assert_eq!(
            normalize_url("127.0.0.1:3000/sign-in"),
            "http://127.0.0.1:3000/sign-in"
        );
    }

    #[test]
    fn keeps_non_http_schemes_intact() {
        assert_eq!(normalize_url("about:blank"), "about:blank");
    }

    #[test]
    fn converts_plain_phrases_to_google_searches() {
        assert_eq!(
            normalize_url("cmux browser"),
            "https://www.google.com/search?q=cmux+browser"
        );
    }
}

const TOOLBAR_HTML: &str = r#"<!doctype html>
<html>
<head>
  <meta charset="utf-8">
  <style>
    :root {
      --accent: #F26B38;
      --bg: #101214;
      --border: #2A3034;
      --muted: #9EA4A8;
      --success: #42D6A4;
      --surface: #181C1F;
      --surface-2: #20262A;
      --text: #F4F1EA;
      --warning: #F4B860;
    }
    * { box-sizing: border-box; }
    html, body { margin: 0; width: 100%; height: 100%; overflow: hidden; background: transparent; }
    body {
      font: 13px Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
      color: var(--text);
    }
    .bar {
      display: grid;
      grid-template-columns: auto auto minmax(260px, 1fr) auto;
      grid-template-rows: 40px 30px;
      gap: 3px 8px;
      align-items: center;
      height: 88px;
      padding: 11px 10px 14px 92px;
      user-select: none;
      background: var(--bg);
      border-bottom: 1px solid var(--border);
    }
    .brand, .actions, .nav-cluster, .tabs {
      display: flex;
      align-items: center;
    }
    .drag-region {
      cursor: default;
    }
    .brand {
      gap: 8px;
      min-width: 116px;
      grid-column: 1;
      grid-row: 1;
    }
    .mark {
      display: grid;
      place-items: center;
      width: 22px;
      height: 22px;
      border-radius: 6px;
      color: #160B06;
      background: var(--accent);
      font: 800 12px "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, monospace;
      box-shadow: 0 0 0 1px rgba(242, 107, 56, 0.22);
    }
    .brand-copy {
      display: grid;
      gap: 2px;
      min-width: 0;
    }
    .brand-title {
      font-size: 12px;
      font-weight: 800;
      letter-spacing: 0;
      white-space: nowrap;
    }
    .brand-subtitle {
      color: var(--muted);
      font: 700 8px "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, monospace;
      letter-spacing: 0;
      text-transform: uppercase;
      white-space: nowrap;
    }
    .badge {
      min-width: 52px;
      height: 22px;
      padding: 0 7px;
      border: 1px solid color-mix(in srgb, var(--success) 46%, var(--border));
      border-radius: 999px;
      color: var(--success);
      background: rgba(66, 214, 164, 0.08);
      font: 800 9px "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, monospace;
      line-height: 20px;
      text-align: center;
      white-space: nowrap;
    }
    .nav-cluster {
      grid-column: 2 / span 2;
      grid-row: 1;
      gap: 5px;
      min-width: 0;
      padding: 4px;
      border: 1px solid var(--border);
      border-radius: 9px;
      background: var(--surface);
      box-shadow: inset 0 1px 0 rgba(244, 241, 234, 0.03);
    }
    .url-wrap {
      position: relative;
      flex: 1;
      min-width: 120px;
    }
    .history-actions {
      display: flex;
      align-items: center;
      gap: 2px;
      padding-right: 3px;
      border-right: 1px solid var(--border);
    }
    .history-actions button {
      width: 28px;
      min-width: 28px;
      color: var(--muted);
      background: transparent;
      border-color: transparent;
    }
    .history-actions button:hover {
      color: var(--text);
      border-color: var(--border);
    }
    .url-dot {
      position: absolute;
      left: 12px;
      top: 50%;
      width: 8px;
      height: 8px;
      border-radius: 999px;
      background: var(--success);
      transform: translateY(-50%);
      box-shadow: 0 0 0 4px rgba(66, 214, 164, 0.10);
      pointer-events: none;
    }
    input {
      width: 100%;
      height: 32px;
      border: 1px solid transparent;
      border-radius: 7px;
      padding: 0 12px 0 30px;
      color: var(--text);
      background: var(--bg);
      outline: none;
      font: inherit;
      font-size: 12px;
      font-weight: 600;
      letter-spacing: 0;
      user-select: text;
    }
    input:focus {
      border-color: var(--accent);
      box-shadow: 0 0 0 3px rgba(242, 107, 56, 0.16);
    }
    .actions {
      grid-column: 4;
      grid-row: 1;
      gap: 5px;
      justify-content: flex-end;
      min-width: 0;
      position: relative;
    }
    .tabs {
      grid-column: 1 / span 4;
      grid-row: 2;
      gap: 5px;
      min-width: 0;
      overflow: hidden;
      margin-left: -2px;
    }
    .tab-list {
      display: flex;
      gap: 5px;
      min-width: 0;
      overflow: hidden;
      flex: 1;
    }
    .tab {
      display: grid;
      grid-template-columns: minmax(0, 1fr) 18px;
      align-items: center;
      gap: 5px;
      min-width: 96px;
      max-width: 210px;
      height: 26px;
      padding: 0 5px 0 10px;
      border: 1px solid var(--border);
      border-radius: 8px;
      color: var(--muted);
      background: transparent;
      box-shadow: none;
    }
    .tab.active {
      color: var(--text);
      background: var(--surface);
      border-color: color-mix(in srgb, var(--accent) 32%, var(--border));
    }
    .tab-title {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      font-size: 11px;
      font-weight: 700;
      letter-spacing: 0;
    }
    .tab-close {
      display: grid;
      place-items: center;
      width: 18px;
      height: 18px;
      border: 0;
      border-radius: 5px;
      color: inherit;
      background: transparent;
      padding: 0;
    }
    .tab-close svg {
      width: 12px;
      height: 12px;
    }
    .tab-close:hover {
      color: var(--text);
      background: rgba(244, 241, 234, 0.08);
    }
    button {
      height: 32px;
      width: 32px;
      min-width: 32px;
      border: 1px solid var(--border);
      border-radius: 7px;
      padding: 0;
      color: var(--text);
      background: var(--surface-2);
      font: inherit;
      font-weight: 800;
      letter-spacing: 0;
      white-space: nowrap;
      cursor: default;
      box-shadow: none;
      position: relative;
      display: grid;
      place-items: center;
    }
    button.primary {
      border-color: var(--accent);
      color: #160B06;
      background: var(--accent);
      box-shadow: none;
    }
    button.ghost {
      color: var(--muted);
      background: transparent;
    }
    button.success {
      border-color: color-mix(in srgb, var(--success) 42%, var(--border));
      color: var(--success);
      background: rgba(66, 214, 164, 0.08);
    }
    button.warning {
      border-color: color-mix(in srgb, var(--warning) 42%, var(--border));
      color: var(--warning);
      background: rgba(244, 184, 96, 0.08);
    }
    .menu {
      display: none;
      position: absolute;
      top: 38px;
      right: 0;
      z-index: 10;
      width: 216px;
      padding: 6px;
      border: 1px solid var(--border);
      border-radius: 9px;
      background: color-mix(in srgb, var(--surface) 96%, black);
      box-shadow: 0 18px 44px rgba(0, 0, 0, 0.38);
    }
    .menu.open { display: grid; gap: 2px; }
    .menu-item {
      grid-template-columns: 20px minmax(0, 1fr);
      justify-content: start;
      width: 100%;
      height: 34px;
      padding: 0 9px;
      gap: 9px;
      border: 0;
      color: var(--text);
      background: transparent;
      font-size: 12px;
      font-weight: 700;
      text-align: left;
    }
    .menu-item svg {
      width: 15px;
      height: 15px;
    }
    .menu-item span {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    .menu-item.warning { color: var(--warning); }
    .menu-item.success { color: var(--success); }
    button:hover {
      border-color: color-mix(in srgb, var(--accent) 34%, var(--border));
      background: #262D31;
    }
    button:active { transform: translateY(1px); }
    button svg {
      width: 15px;
      height: 15px;
      stroke: currentColor;
      stroke-width: 2;
      stroke-linecap: round;
      stroke-linejoin: round;
      fill: none;
      pointer-events: none;
    }
    button[data-tooltip]::before,
    button[data-tooltip]::after {
      opacity: 0;
      pointer-events: none;
      position: absolute;
      left: 50%;
      z-index: 5;
      transition: opacity 120ms ease, transform 120ms ease;
    }
    button[data-tooltip]::before {
      content: attr(data-tooltip);
      top: calc(100% + 9px);
      transform: translate(-50%, -2px);
      min-width: max-content;
      padding: 6px 8px;
      border: 1px solid var(--border);
      border-radius: 8px;
      color: var(--text);
      background: var(--surface);
      box-shadow: 0 12px 28px rgba(0, 0, 0, 0.34);
      font: 700 10px Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
      white-space: nowrap;
    }
    button[data-tooltip]::after {
      content: "";
      top: calc(100% + 4px);
      transform: translate(-50%, -2px) rotate(45deg);
      width: 8px;
      height: 8px;
      border-left: 1px solid var(--border);
      border-top: 1px solid var(--border);
      background: var(--surface);
    }
    button[data-tooltip]:hover::before,
    button[data-tooltip]:hover::after {
      opacity: 1;
      transform: translate(-50%, 0);
    }
    button[data-tooltip]:hover::after {
      transform: translate(-50%, 0) rotate(45deg);
    }
    @media (max-width: 920px) {
      .brand-copy { display: none; }
      .brand { min-width: 84px; }
      .tab { min-width: 72px; max-width: 140px; }
      .bar { grid-template-columns: auto minmax(180px, 1fr) auto; }
      .nav-cluster { grid-column: 2; }
      .actions { grid-column: 3; }
    }
  </style>
</head>
<body>
  <div class="bar">
    <div class="brand">
      <div class="mark">D</div>
      <div class="brand-copy">
        <div class="brand-title">DevBrowser</div>
        <div class="brand-subtitle">State Lab</div>
      </div>
      <div class="badge">__MODE__</div>
    </div>
    <div class="tabs">
      <div class="tab-list" id="tabs"></div>
      <button id="newTab" aria-label="New tab" data-tooltip="New tab">
        <svg viewBox="0 0 24 24"><path d="M12 5v14"/><path d="M5 12h14"/></svg>
      </button>
    </div>
    <div class="nav-cluster">
      <div class="history-actions">
        <button class="ghost" id="back" aria-label="Back" data-tooltip="Back">
          <svg viewBox="0 0 24 24"><path d="m15 18-6-6 6-6"/></svg>
        </button>
        <button class="ghost" id="forward" aria-label="Forward" data-tooltip="Forward">
          <svg viewBox="0 0 24 24"><path d="m9 18 6-6-6-6"/></svg>
        </button>
      </div>
      <div class="url-wrap">
        <div class="url-dot"></div>
        <input id="url" value="__URL__" spellcheck="false" autocomplete="off" />
      </div>
      <button class="primary" id="go" aria-label="Go" data-tooltip="Go">
        <svg viewBox="0 0 24 24"><path d="M5 12h14"/><path d="m13 6 6 6-6 6"/></svg>
      </button>
      <button class="ghost" id="reload" aria-label="Reload" data-tooltip="Reload">
        <svg viewBox="0 0 24 24"><path d="M21 12a9 9 0 1 1-2.64-6.36"/><path d="M21 3v6h-6"/></svg>
      </button>
    </div>
    <div class="actions">
      <button class="ghost" id="more" aria-label="Options" data-tooltip="Options">
        <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="1"/><circle cx="19" cy="12" r="1"/><circle cx="5" cy="12" r="1"/></svg>
      </button>
    </div>
  </div>
  <script>
    const url = document.getElementById('url');
    const tabs = document.getElementById('tabs');
    const more = document.getElementById('more');
    const send = (message) => window.ipc.postMessage(message);
    const isInteractiveTarget = (target) => Boolean(target.closest('button, input, .tab, .tab-close'));
    const editCommands = { c: 'copy', x: 'cut', v: 'paste', a: 'select-all' };
    document.querySelector('.bar').addEventListener('mousedown', (event) => {
      if (event.button === 0 && !isInteractiveTarget(event.target)) {
        send('drag-window');
      }
    });
    document.addEventListener('mousedown', (event) => {
      if (!event.target.closest('#more')) send('options-menu:closed');
    }, true);
    document.addEventListener('keydown', (event) => {
      if (!event.metaKey || event.ctrlKey || event.altKey) return;
      const command = editCommands[event.key.toLowerCase()];
      if (!command) return;
      event.preventDefault();
      send(`toolbar-edit:${command}`);
    }, true);
    document.getElementById('back').onclick = () => send('back');
    document.getElementById('forward').onclick = () => send('forward');
    document.getElementById('go').onclick = () => send(`navigate:${url.value}`);
    document.getElementById('reload').onclick = () => send('reload');
    document.getElementById('newTab').onclick = () => send('new-tab');
    more.onclick = (event) => {
      event.stopPropagation();
      send('options-menu:toggle');
    };
    url.addEventListener('keydown', (event) => {
      if (event.key === 'Enter') send(`navigate:${url.value}`);
    });
    window.setCurrentUrl = (nextUrl) => { url.value = nextUrl; };
    window.setTabs = (items) => {
      tabs.replaceChildren(...items.map((item) => {
        const tab = document.createElement('div');
        tab.className = `tab${item.active ? ' active' : ''}`;
        tab.title = item.url;
        tab.onclick = () => send(`switch-tab:${item.id}`);

        const title = document.createElement('div');
        title.className = 'tab-title';
        title.textContent = item.title || 'New Tab';

        const close = document.createElement('button');
        close.className = 'tab-close';
        close.setAttribute('aria-label', 'Close tab');
        close.innerHTML = '<svg viewBox="0 0 24 24"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>';
        close.onclick = (event) => {
          event.stopPropagation();
          send(`close-tab:${item.id}`);
        };

        tab.append(title, close);
        return tab;
      }));
    };
  </script>
</body>
</html>"#;

const OPTIONS_PANEL_HTML: &str = r#"<!doctype html>
<html>
<head>
  <meta charset="utf-8">
  <style>
    :root {
      --accent: #F26B38;
      --border: #2A3034;
      --surface: #181C1F;
      --text: #F4F1EA;
      --success: #42D6A4;
      --warning: #F4B860;
    }
    * { box-sizing: border-box; }
    html, body {
      margin: 0;
      width: 100%;
      height: 100%;
      overflow: hidden;
      background: transparent;
      font: 13px Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    }
    body { color: var(--text); }
    .scrim {
      position: fixed;
      inset: 0;
      background: transparent;
    }
    .menu {
      position: absolute;
      top: 0;
      right: 0;
      z-index: 1;
      display: grid;
      gap: 2px;
      width: 216px;
      padding: 6px;
      border: 1px solid var(--border);
      border-radius: 9px;
      background: color-mix(in srgb, var(--surface) 96%, black);
      box-shadow: 0 18px 44px rgba(0, 0, 0, 0.38);
    }
    button {
      display: grid;
      grid-template-columns: 20px minmax(0, 1fr);
      align-items: center;
      justify-content: start;
      gap: 9px;
      width: 100%;
      height: 34px;
      padding: 0 9px;
      border: 0;
      border-radius: 7px;
      color: var(--text);
      background: transparent;
      font: 700 12px Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
      text-align: left;
    }
    button:hover { background: rgba(244, 241, 234, 0.08); }
    button.warning { color: var(--warning); }
    button.success { color: var(--success); }
    svg {
      width: 15px;
      height: 15px;
      stroke: currentColor;
      stroke-width: 2;
      stroke-linecap: round;
      stroke-linejoin: round;
      fill: none;
      pointer-events: none;
    }
    span {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
  </style>
</head>
<body>
  <div class="scrim" id="scrim"></div>
  <div class="menu">
    <button id="downloads">
      <svg viewBox="0 0 24 24"><path d="M12 3v12"/><path d="m7 10 5 5 5-5"/><path d="M5 21h14"/></svg>
      <span>Downloads</span>
    </button>
    <button id="tools">
      <svg viewBox="0 0 24 24"><path d="m18 16 4-4-4-4"/><path d="m6 8-4 4 4 4"/><path d="m14.5 4-5 16"/></svg>
      <span>DevTools</span>
    </button>
    <button class="warning" id="clearSiteData" title="Limpar cookies, cache e armazenamento do site atual">
      <svg viewBox="0 0 24 24"><path d="M3 6h18"/><path d="M8 6V4h8v2"/><path d="m19 6-1 14H6L5 6"/><path d="M10 11v5"/><path d="M14 11v5"/></svg>
      <span>Limpar dados do site</span>
    </button>
    <button id="normal">
      <svg viewBox="0 0 24 24"><rect x="3" y="4" width="18" height="16" rx="2"/><path d="M8 12h8"/><path d="M12 8v8"/></svg>
      <span>Nova janela normal</span>
    </button>
    <button class="success" id="isolated">
      <svg viewBox="0 0 24 24"><path d="M12 3 5 6v5c0 4.5 3 8.2 7 10 4-1.8 7-5.5 7-10V6l-7-3Z"/><path d="M9 12h6"/><path d="M12 9v6"/></svg>
      <span>Nova janela isolada</span>
    </button>
  </div>
  <script>
    const send = (message) => window.ipc.postMessage(message);
    const action = (id, message) => {
      document.getElementById(id).onclick = () => {
        send('options-menu:closed');
        send(message);
      };
    };
    action('downloads', 'show-downloads');
    action('tools', 'devtools');
    action('clearSiteData', 'clear-site-data');
    action('normal', 'new-normal');
    action('isolated', 'new-isolated');
    document.addEventListener('mousedown', (event) => {
      if (!event.target.closest('.menu')) send('options-menu:closed');
    });
    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') send('options-menu:closed');
    });
  </script>
</body>
</html>"#;

const DOWNLOAD_PANEL_HTML: &str = r#"<!doctype html>
<html>
<head>
  <meta charset="utf-8">
  <style>
    :root {
      --accent: #F26B38;
      --bg: rgba(6, 8, 10, 0.52);
      --border: #2A3034;
      --muted: #9EA4A8;
      --surface: #181C1F;
      --surface-2: #20262A;
      --text: #F4F1EA;
      --success: #42D6A4;
      --warning: #F4B860;
    }
    * { box-sizing: border-box; }
    html, body { margin: 0; width: 100%; height: 100%; overflow: hidden; }
    body {
      display: grid;
      place-items: center;
      padding: 24px;
      color: var(--text);
      background: var(--bg);
      font: 13px Inter, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif;
    }
    .dialog {
      width: min(560px, calc(100vw - 48px));
      max-height: min(520px, calc(100vh - 48px));
      display: grid;
      grid-template-rows: auto minmax(0, 1fr);
      border: 1px solid var(--border);
      border-radius: 10px;
      background: color-mix(in srgb, var(--surface) 97%, black);
      box-shadow: 0 26px 80px rgba(0, 0, 0, 0.42);
      overflow: hidden;
    }
    header {
      display: flex;
      align-items: center;
      justify-content: space-between;
      gap: 12px;
      padding: 14px 14px 12px 16px;
      border-bottom: 1px solid var(--border);
    }
    h1 {
      margin: 0;
      font-size: 14px;
      line-height: 1;
      letter-spacing: 0;
    }
    .list {
      display: grid;
      gap: 6px;
      padding: 10px;
      overflow: auto;
    }
    .empty {
      display: grid;
      place-items: center;
      min-height: 180px;
      color: var(--muted);
      text-align: center;
    }
    .item {
      display: grid;
      grid-template-columns: 32px minmax(0, 1fr) auto;
      align-items: center;
      gap: 10px;
      min-height: 54px;
      padding: 8px;
      border: 1px solid var(--border);
      border-radius: 8px;
      background: var(--surface-2);
    }
    .file-icon {
      display: grid;
      place-items: center;
      width: 32px;
      height: 32px;
      border-radius: 8px;
      color: var(--accent);
      background: rgba(242, 107, 56, 0.08);
    }
    .meta { min-width: 0; }
    .name {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      font-weight: 800;
      font-size: 12px;
    }
    .sub {
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
      margin-top: 3px;
      color: var(--muted);
      font: 700 10px "JetBrains Mono", ui-monospace, SFMono-Regular, Menlo, monospace;
    }
    .status {
      display: inline-flex;
      align-items: center;
      gap: 5px;
      color: var(--muted);
    }
    .status.complete { color: var(--success); }
    .status.failed { color: var(--warning); }
    button {
      display: grid;
      place-items: center;
      width: 30px;
      height: 30px;
      border: 1px solid var(--border);
      border-radius: 7px;
      color: var(--text);
      background: transparent;
      padding: 0;
    }
    button:hover { background: rgba(244, 241, 234, 0.07); }
    button:disabled { opacity: 0.45; }
    svg {
      width: 15px;
      height: 15px;
      stroke: currentColor;
      stroke-width: 2;
      stroke-linecap: round;
      stroke-linejoin: round;
      fill: none;
      pointer-events: none;
    }
    .row-actions {
      display: flex;
      align-items: center;
      gap: 6px;
    }
  </style>
</head>
<body>
  <section class="dialog" role="dialog" aria-modal="true" aria-labelledby="downloads-title">
    <header>
      <h1 id="downloads-title">Downloads</h1>
      <button id="close" aria-label="Fechar">
        <svg viewBox="0 0 24 24"><path d="M18 6 6 18"/><path d="m6 6 12 12"/></svg>
      </button>
    </header>
    <div class="list" id="downloads"></div>
  </section>
  <script>
    const send = (message) => window.ipc.postMessage(message);
    const list = document.getElementById('downloads');
    const statusLabels = {
      'in-progress': 'Baixando',
      complete: 'Concluido',
      failed: 'Falhou'
    };
    const fileIcon = '<svg viewBox="0 0 24 24"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8Z"/><path d="M14 2v6h6"/></svg>';
    document.getElementById('close').onclick = () => send('hide-downloads');
    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') send('hide-downloads');
    });
    document.body.addEventListener('mousedown', (event) => {
      if (!event.target.closest('.dialog')) send('hide-downloads');
    });
    window.setDownloads = (items) => {
      if (!items.length) {
        list.innerHTML = '<div class="empty">Nenhum download ainda.</div>';
        return;
      }
      list.replaceChildren(...items.map((item) => {
        const row = document.createElement('div');
        row.className = 'item';

        const icon = document.createElement('div');
        icon.className = 'file-icon';
        icon.innerHTML = fileIcon;

        const meta = document.createElement('div');
        meta.className = 'meta';
        meta.innerHTML = `
          <div class="name">${escapeHtml(item.fileName)}</div>
          <div class="sub"><span class="status ${item.status}">${statusLabels[item.status] || item.status}</span> · ${escapeHtml(item.path)}</div>
        `;

        const actions = document.createElement('div');
        actions.className = 'row-actions';

        const open = document.createElement('button');
        open.setAttribute('aria-label', 'Abrir download');
        open.disabled = item.status !== 'complete';
        open.innerHTML = '<svg viewBox="0 0 24 24"><path d="M5 12h14"/><path d="m13 6 6 6-6 6"/></svg>';
        open.onclick = () => send(`open-download:${item.id}`);

        const reveal = document.createElement('button');
        reveal.setAttribute('aria-label', 'Mostrar no Finder');
        reveal.innerHTML = '<svg viewBox="0 0 24 24"><path d="M4 12v7a1 1 0 0 0 1 1h14a1 1 0 0 0 1-1v-7"/><path d="M16 6l-4-4-4 4"/><path d="M12 2v13"/></svg>';
        reveal.onclick = () => send(`reveal-download:${item.id}`);

        actions.append(open, reveal);
        row.append(icon, meta, actions);
        return row;
      }));
    };
    function escapeHtml(value) {
      return String(value)
        .replaceAll('&', '&amp;')
        .replaceAll('<', '&lt;')
        .replaceAll('>', '&gt;')
        .replaceAll('"', '&quot;')
        .replaceAll("'", '&#039;');
    }
    window.setDownloads([]);
  </script>
</body>
</html>"#;
