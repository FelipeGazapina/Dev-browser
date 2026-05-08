# DevBrowser

Developer-first browser prototype focused on isolated anonymous sessions.

The MVP direction is a Rust desktop shell backed by Chromium through CEF. Servo remains the long-term Rust-native research path after the product is validated.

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

Start the local test server:

```sh
node tools/session-test/server.js
```

Then build and open the preview app:

```sh
./scripts/bundle-preview-macos.sh
open target/preview-bundle/DevBrowserPreview.app
```

## Rust Setup

Verify the Rust workspace:

```sh
./scripts/check-toolchain.sh
cargo test --workspace
```

The CEF spike also needs native build tools on macOS:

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
http://127.0.0.1:3000/session-test
```

The preview can navigate to another URL from the toolbar, open multiple tabs in the same window context, open a second normal window, open an isolated/incognito window, clear browsing data for the current window context, and open WebKit DevTools.

Tabs are not isolated from each other. A normal window's tabs share that window's normal browser state, and an isolated window's tabs share that isolated window state.

## PoC Success Criteria

1. Create normal browser context.
2. Create at least three isolated anonymous contexts.
3. Confirm cookies and browser storage do not leak between contexts.
4. Confirm DevTools opens for each context.
5. Confirm closing an isolated window removes temporary session data.
