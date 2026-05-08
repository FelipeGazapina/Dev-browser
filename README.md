# DevBrowser

Developer-first browser prototype focused on isolated anonymous sessions.

The current usable app is a macOS WebKit preview browser. It has a normal profile for day-to-day browsing and isolated windows for disposable sessions. The long-term direction is a Rust desktop shell backed by Chromium through CEF once the product shape is validated.

## Quick Start

### Requirements

- macOS 11 or newer
- Rust toolchain with `cargo`
- Git

Install Rust if `cargo --version` fails:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
```

Clone and run:

```sh
git clone git@github.com:FelipeGazapina/Dev-browser.git
cd Dev-browser
./scripts/check-toolchain.sh
./scripts/bundle-preview-macos.sh
open target/preview-bundle/DevBrowserPreview.app
```

If you cloned with HTTPS instead of SSH:

```sh
git clone https://github.com/FelipeGazapina/Dev-browser.git
```

You can also run the preview directly without creating the `.app` bundle:

```sh
./scripts/run-preview.sh
```

Open an isolated/incognito window:

```sh
./scripts/run-preview-incognito.sh
```

Open a specific URL:

```sh
./scripts/run-preview.sh --url=https://accounts.google.com
```

Build output:

```txt
target/preview-bundle/DevBrowserPreview.app
```

## Current Features

- Browser window with native macOS chrome.
- URL bar with direct URL navigation and Google search fallback.
- Back, forward, reload, tabs, downloads dialog, and DevTools.
- Normal profile persists browser state between launches.
- Isolated windows use ephemeral browser state.
- Action menu with site data clearing.

## Goal

Validate the riskiest product capability before building a full browser:

- Open multiple isolated browser windows at the same time.
- Give each isolated window its own cookies, localStorage, sessionStorage, IndexedDB, service workers, and cache.
- Destroy the temporary session state when the window closes.
- Keep Chromium DevTools available for developer workflows.

## Repository Layout

```txt
crates/devbrowser-core/   Rust session model and path lifecycle
crates/devbrowser-app/    Rust desktop shell, native preview app, and CEF spike
docs/                     Product and technical notes
scripts/                  Local helper scripts
tools/session-test/       Dependency-free local web page for storage isolation tests
```

## Current Status

This repository now has a tangible macOS preview app: `DevBrowserPreview.app` opens a native browser-like window with tabs, URL bar, reload, storage clear, DevTools, and one-click normal or isolated windows.

Optional: start the local storage isolation test server:

```sh
node tools/session-test/server.js
```

Then open the test page from the browser:

```sh
http://127.0.0.1:3000/session-test
```

## Rust Setup

Verify the Rust workspace:

```sh
./scripts/check-toolchain.sh
cargo test --workspace
```

## CEF Spike

The CEF/Chromium path is experimental. The app you should run today is `DevBrowserPreview.app`.

The CEF spike needs native build tools on macOS:

```sh
brew install cmake ninja
```

Then verify the feature-gated adapter compiles:

```sh
cargo check -p devbrowser-app --features cef-spike
```

To build the first macOS CEF app bundle:

```sh
./scripts/bundle-macos.sh
```

The bundle is written to:

```txt
target/cef-bundle/DevBrowserPoC.app
```

## Palpable Preview App

While the CEF macOS bootstrap is being stabilized, the repo includes a working native WebView preview with basic browser controls:

```sh
./scripts/run-preview.sh
```

For an isolated/incognito preview window:

```sh
./scripts/run-preview-incognito.sh
```

To build a macOS app you can open directly:

```sh
./scripts/bundle-preview-macos.sh
open target/preview-bundle/DevBrowserPreview.app
```

Both load:

```txt
https://www.google.com
```

The preview can navigate to another URL from the toolbar, open multiple tabs in the same window context, open a second normal window, open an isolated/incognito window, clear browsing data for the current window context, and open WebKit DevTools.

Tabs are not isolated from each other. A normal window's tabs share that window's normal browser state, and an isolated window's tabs share that isolated window state.

## Troubleshooting

### `cargo: No such file or directory`

Install Rust and reload your shell:

```sh
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
cargo --version
```

The scripts use `cargo` from your PATH. You can also point to a custom binary:

```sh
CARGO_BIN=/path/to/cargo ./scripts/bundle-preview-macos.sh
```

### macOS says the app cannot be opened

Because this is a local unsigned development build, you may need to right-click the app and choose **Open** once.

### I want a clean browser profile

Use the browser action menu and choose **Limpar dados do site** for the current site. To remove the normal profile cookie backup entirely:

```sh
rm -rf "$HOME/Library/Application Support/DevBrowserPreview"
```

## PoC Success Criteria

1. Create normal browser context.
2. Create at least three isolated anonymous contexts.
3. Confirm cookies and browser storage do not leak between contexts.
4. Confirm DevTools opens for each context.
5. Confirm closing an isolated window removes temporary session data.
