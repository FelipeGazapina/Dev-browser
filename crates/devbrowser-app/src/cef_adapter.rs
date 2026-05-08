use std::error::Error;
use std::fmt;
use std::path::PathBuf;

use devbrowser_core::{BrowserSession, SessionKind};

#[derive(Clone, Debug)]
pub struct BrowserWindowSpec {
    pub title: String,
    pub url: String,
    pub session_id: String,
    pub session_kind: SessionKind,
    pub storage_path: PathBuf,
    pub open_devtools: bool,
}

impl BrowserWindowSpec {
    pub fn new(title: impl Into<String>, url: impl Into<String>, session: &BrowserSession) -> Self {
        Self {
            title: title.into(),
            url: url.into(),
            session_id: session.id.to_string(),
            session_kind: session.kind.clone(),
            storage_path: session.storage_path.clone(),
            open_devtools: false,
        }
    }

    pub fn with_devtools(mut self) -> Self {
        self.open_devtools = true;
        self
    }
}

#[derive(Debug)]
pub enum CefAdapterError {
    #[cfg(not(feature = "cef-spike"))]
    Unavailable(&'static str),
    #[cfg(feature = "cef-spike")]
    NativeInit(&'static str),
    #[cfg(feature = "cef-spike")]
    ProcessExit(i32),
}

impl fmt::Display for CefAdapterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            #[cfg(not(feature = "cef-spike"))]
            Self::Unavailable(message) => f.write_str(message),
            #[cfg(feature = "cef-spike")]
            Self::NativeInit(message) => f.write_str(message),
            #[cfg(feature = "cef-spike")]
            Self::ProcessExit(code) => write!(f, "CEF subprocess exited with code {code}"),
        }
    }
}

impl Error for CefAdapterError {}

pub type CefAdapterResult<T> = Result<T, CefAdapterError>;

pub struct CefAdapter {
    cef_enabled: bool,
}

impl CefAdapter {
    pub fn new() -> Self {
        Self {
            cef_enabled: cfg!(feature = "cef-spike"),
        }
    }

    pub fn is_enabled(&self) -> bool {
        self.cef_enabled
    }

    pub fn open_window(&self, spec: &BrowserWindowSpec) -> CefAdapterResult<()> {
        #[cfg(feature = "cef-spike")]
        {
            cef_spike::open_window(spec)
        }

        #[cfg(not(feature = "cef-spike"))]
        {
            let _summary = spec.summary();
            Err(CefAdapterError::Unavailable(
                "CEF adapter is scaffolded but disabled. Re-run with `cargo run -p devbrowser-app --features cef-spike -- --open-isolated` after the CEF binary setup is complete.",
            ))
        }
    }
}

impl Default for CefAdapter {
    fn default() -> Self {
        Self::new()
    }
}

impl BrowserWindowSpec {
    fn summary(&self) -> String {
        format!(
            "title={} url={} session={} kind={} storage={} devtools={}",
            self.title,
            self.url,
            self.session_id,
            self.session_kind,
            self.storage_path.display(),
            self.open_devtools
        )
    }
}

#[cfg(feature = "cef-spike")]
mod cef_spike {
    use super::{BrowserWindowSpec, CefAdapterError, CefAdapterResult};
    use cef::rc::Rc;
    use cef::{wrap_browser_view_delegate, wrap_window_delegate};
    use cef::{
        BrowserViewDelegate, ImplBrowserViewDelegate, ImplPanelDelegate, ImplViewDelegate,
        ImplWindowDelegate, WindowDelegate, WrapBrowserViewDelegate, WrapWindowDelegate,
    };
    use cef::{ImplBrowser, ImplBrowserHost, ImplBrowserView, ImplPanel, ImplWindow};
    use devbrowser_core::SessionKind;

    pub fn open_window(spec: &BrowserWindowSpec) -> CefAdapterResult<()> {
        println!("opening {}", spec.summary());

        let mut runtime = CefRuntime::initialize()?;
        runtime.open_window(spec)?;
        runtime.run();

        Ok(())
    }

    struct CefRuntime {
        #[cfg(target_os = "macos")]
        _library_loader: cef::library_loader::LibraryLoader,
        _args: cef::args::Args,
    }

    impl CefRuntime {
        fn initialize() -> CefAdapterResult<Self> {
            #[cfg(target_os = "macos")]
            let library_loader = {
                let current_exe = std::env::current_exe()
                    .map_err(|_| CefAdapterError::NativeInit("failed to resolve current exe"))?;
                let loader = cef::library_loader::LibraryLoader::new(&current_exe, false);
                if !loader.load() {
                    return Err(CefAdapterError::NativeInit("failed to load CEF framework"));
                }
                loader
            };

            let args = cef::args::Args::new();
            let current_exe = std::env::current_exe()
                .map_err(|_| CefAdapterError::NativeInit("failed to resolve current exe"))?;
            let macos_dir = current_exe
                .parent()
                .ok_or(CefAdapterError::NativeInit("failed to resolve MacOS dir"))?;
            let contents_dir = macos_dir.parent().ok_or(CefAdapterError::NativeInit(
                "failed to resolve Contents dir",
            ))?;
            let app_bundle = contents_dir
                .parent()
                .ok_or(CefAdapterError::NativeInit("failed to resolve app bundle"))?;
            let frameworks_dir = contents_dir.join("Frameworks");
            let helper_path = frameworks_dir
                .join("DevBrowserPoC Helper.app")
                .join("Contents")
                .join("MacOS")
                .join("DevBrowserPoC Helper");

            let is_subprocess = std::env::args().any(|arg| arg.starts_with("--type="));
            let exit_code = if is_subprocess {
                cef::execute_process(Some(args.as_main_args()), None, std::ptr::null_mut())
            } else {
                -1
            };

            if exit_code >= 0 {
                return Err(CefAdapterError::ProcessExit(exit_code));
            }

            let settings = cef::Settings {
                no_sandbox: 1,
                browser_subprocess_path: cef::CefString::from(
                    helper_path.to_string_lossy().as_ref(),
                ),
                framework_dir_path: cef::CefString::from(
                    frameworks_dir
                        .join("Chromium Embedded Framework.framework")
                        .to_string_lossy()
                        .as_ref(),
                ),
                main_bundle_path: cef::CefString::from(app_bundle.to_string_lossy().as_ref()),
                remote_debugging_port: 9222,
                root_cache_path: cef::CefString::from(
                    std::env::current_dir()
                        .map_err(|_| CefAdapterError::NativeInit("failed to resolve cwd"))?
                        .join(".devbrowser")
                        .join("cef-root")
                        .to_string_lossy()
                        .as_ref(),
                ),
                cache_path: cef::CefString::from(
                    std::env::current_dir()
                        .map_err(|_| CefAdapterError::NativeInit("failed to resolve cwd"))?
                        .join(".devbrowser")
                        .join("cef-root")
                        .join("default")
                        .to_string_lossy()
                        .as_ref(),
                ),
                log_file: cef::CefString::from(
                    std::env::current_dir()
                        .map_err(|_| CefAdapterError::NativeInit("failed to resolve cwd"))?
                        .join(".devbrowser")
                        .join("devbrowser-cef.log")
                        .to_string_lossy()
                        .as_ref(),
                ),
                log_severity: cef::LogSeverity::WARNING,
                command_line_args_disabled: 0,
                use_views_default_popup: 1,
                ..Default::default()
            };

            println!("cef: initialize");
            let initialized = cef::initialize(
                Some(args.as_main_args()),
                Some(&settings),
                None,
                std::ptr::null_mut(),
            );
            println!("cef: initialize result {initialized}");

            if initialized != 1 {
                return Err(CefAdapterError::NativeInit(
                    "cef_initialize returned failure",
                ));
            }

            Ok(Self {
                #[cfg(target_os = "macos")]
                _library_loader: library_loader,
                _args: args,
            })
        }

        fn open_window(&mut self, spec: &BrowserWindowSpec) -> CefAdapterResult<()> {
            println!("cef: create request context");
            let request_settings = match spec.session_kind {
                SessionKind::Normal => {
                    std::fs::create_dir_all(&spec.storage_path).map_err(|_| {
                        CefAdapterError::NativeInit("failed to create session storage path")
                    })?;
                    cef::RequestContextSettings {
                        cache_path: cef::CefString::from(
                            spec.storage_path.to_string_lossy().as_ref(),
                        ),
                        persist_session_cookies: 1,
                        ..Default::default()
                    }
                }
                SessionKind::IsolatedAnonymous => cef::RequestContextSettings {
                    persist_session_cookies: 0,
                    ..Default::default()
                },
            };

            let mut request_context =
                cef::request_context_create_context(Some(&request_settings), None).ok_or(
                    CefAdapterError::NativeInit("failed to create CEF request context"),
                )?;

            let browser_settings = cef::BrowserSettings::default();
            let url = cef::CefString::from(spec.url.as_str());
            let mut browser_delegate = DevBrowserViewDelegate::new(spec.session_id.clone());

            println!("cef: create browser view");
            let browser_view = cef::browser_view_create(
                None,
                Some(&url),
                Some(&browser_settings),
                None,
                Some(&mut request_context),
                Some(&mut browser_delegate),
            )
            .ok_or(CefAdapterError::NativeInit(
                "failed to create CEF browser view",
            ))?;

            let mut window_delegate =
                DevBrowserWindowDelegate::new(spec.title.clone(), browser_view, spec.open_devtools);
            println!("cef: create top-level window");
            let window = cef::window_create_top_level(Some(&mut window_delegate)).ok_or(
                CefAdapterError::NativeInit("failed to create top-level window"),
            )?;

            std::mem::forget(window_delegate);
            std::mem::forget(browser_delegate);
            std::mem::forget(request_context);
            std::mem::forget(window);

            Ok(())
        }

        fn run(self) {
            println!("cef: run message loop");
            cef::run_message_loop();
            println!("cef: shutdown");
            cef::shutdown();
        }
    }

    wrap_browser_view_delegate! {
        struct DevBrowserViewDelegate {
            session_id: String,
        }

        impl ViewDelegate {}

        impl BrowserViewDelegate {
            fn on_browser_created(
                &self,
                _browser_view: Option<&mut cef::BrowserView>,
                _browser: Option<&mut cef::Browser>,
            ) {
                println!("browser created for session {}", self.session_id);
            }

            fn on_browser_destroyed(
                &self,
                _browser_view: Option<&mut cef::BrowserView>,
                _browser: Option<&mut cef::Browser>,
            ) {
                println!("browser destroyed for session {}", self.session_id);
                cef::quit_message_loop();
            }

            fn chrome_toolbar_type(
                &self,
                _browser_view: Option<&mut cef::BrowserView>,
            ) -> cef::ChromeToolbarType {
                cef::ChromeToolbarType::LOCATION
            }

            fn browser_runtime_style(&self) -> cef::RuntimeStyle {
                cef::RuntimeStyle::CHROME
            }
        }
    }

    wrap_window_delegate! {
        struct DevBrowserWindowDelegate {
            title: String,
            browser_view: cef::BrowserView,
            open_devtools: bool,
        }

        impl ViewDelegate {}

        impl PanelDelegate {}

        impl WindowDelegate {
            fn on_window_created(&self, window: Option<&mut cef::Window>) {
                if let Some(window) = window {
                    window.set_title(Some(&cef::CefString::from(self.title.as_str())));
                    window.set_to_fill_layout();

                    let mut view = cef::View::from(&self.browser_view);
                    window.add_child_view(Some(&mut view));
                    window.center_window(Some(&cef::Size {
                        width: 1180,
                        height: 780,
                    }));
                    window.show();

                    if self.open_devtools {
                        if let Some(browser) = self.browser_view.browser() {
                            if let Some(host) = browser.host() {
                                let settings = cef::BrowserSettings::default();
                                let window_info = cef::WindowInfo::default();
                                host.show_dev_tools(Some(&window_info), None, Some(&settings), None);
                            }
                        }
                    }
                }
            }

            fn initial_bounds(&self, _window: Option<&mut cef::Window>) -> cef::Rect {
                cef::Rect {
                    x: 80,
                    y: 80,
                    width: 1180,
                    height: 780,
                }
            }

            fn can_close(&self, _window: Option<&mut cef::Window>) -> ::std::os::raw::c_int {
                1
            }

            fn on_window_destroyed(&self, _window: Option<&mut cef::Window>) {
                cef::quit_message_loop();
            }
        }
    }
}
