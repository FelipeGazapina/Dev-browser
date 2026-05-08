#[cfg(feature = "cef-spike")]
fn main() {
    #[cfg(target_os = "macos")]
    let _library_loader = {
        let current_exe = std::env::current_exe().expect("failed to resolve current exe");
        let loader = cef::library_loader::LibraryLoader::new(&current_exe, true);
        if !loader.load() {
            eprintln!("failed to load CEF framework");
            std::process::exit(1);
        }
        loader
    };

    let args = cef::args::Args::new();
    let exit_code = cef::execute_process(Some(args.as_main_args()), None, std::ptr::null_mut());

    std::process::exit(exit_code.max(0));
}

#[cfg(not(feature = "cef-spike"))]
fn main() {
    eprintln!("devbrowser-helper requires --features cef-spike");
    std::process::exit(1);
}
