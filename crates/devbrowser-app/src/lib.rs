pub mod cef_adapter;

use cef_adapter::{BrowserWindowSpec, CefAdapter};
use devbrowser_core::SessionManager;

const SESSION_TEST_URL: &str = "http://127.0.0.1:3000/session-test";

pub fn run_app() -> Result<(), Box<dyn std::error::Error>> {
    let root = std::env::current_dir()?
        .join(".devbrowser")
        .join("cef-root")
        .join("profiles");
    let mut sessions = SessionManager::new(root);
    let adapter = CefAdapter::new();

    let normal = sessions.create_normal_session();
    let isolated_a = sessions.create_isolated_session();
    let isolated_b = sessions.create_isolated_session();

    println!("DevBrowser PoC scaffold");
    println!("normal: {} -> {}", normal.id, normal.storage_path.display());
    println!(
        "isolated: {} -> {}",
        isolated_a.id,
        isolated_a.storage_path.display()
    );
    println!(
        "isolated: {} -> {}",
        isolated_b.id,
        isolated_b.storage_path.display()
    );

    println!("cef enabled: {}", adapter.is_enabled());
    println!("test url: {SESSION_TEST_URL}");

    if std::env::args().any(|arg| arg == "--open-isolated") {
        isolated_a.prepare_storage()?;
        isolated_b.prepare_storage()?;

        let first = BrowserWindowSpec::new("DevBrowser Session A", SESSION_TEST_URL, &isolated_a);
        let second = BrowserWindowSpec::new("DevBrowser Session B", SESSION_TEST_URL, &isolated_b)
            .with_devtools();

        adapter.open_window(&first)?;
        adapter.open_window(&second)?;
    }

    Ok(())
}
