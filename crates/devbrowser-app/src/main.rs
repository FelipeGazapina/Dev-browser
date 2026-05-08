fn main() {
    if let Err(error) = devbrowser_app::run_app() {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}
