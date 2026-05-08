# PoC Plan

## Phase 1: Storage Test Page

Run the local session test page:

```sh
node tools/session-test/server.js
```

Open:

```txt
http://localhost:3000/session-test
```

This page lets us write and read:

- cookies
- localStorage
- sessionStorage
- IndexedDB
- Cache API

## Phase 2: Rust Session Model

Run once Rust is installed:

```sh
cargo test --workspace
cargo run -p devbrowser-app
```

Expected behavior:

- normal sessions share the normal storage path
- isolated sessions receive distinct temporary storage paths

## Phase 3: CEF Spike

Add a CEF browser adapter that creates one Chromium request context per isolated session.

The adapter entrypoint is:

```txt
crates/devbrowser-app/src/cef_adapter.rs
```

The scaffold can be exercised without CEF enabled:

```sh
cargo run -p devbrowser-app
```

Once the native CEF setup is ready, the intended command is:

```sh
cargo run -p devbrowser-app --features cef-spike -- --open-isolated
```

Manual test:

1. Open isolated window A.
2. Save `role=admin` in `/session-test`.
3. Open isolated window B.
4. Confirm B starts empty.
5. Save `role=customer` in B.
6. Confirm A still reads `admin`.
7. Close B.
8. Open isolated window C.
9. Confirm C starts empty.

Success means the core product risk is validated.

## Palpable Preview

The repo also includes a working desktop WebView preview so we can interact with an app-shaped browser while the CEF bootstrap is stabilized. It has tabs, a URL bar, reload, clear-data, DevTools, normal window, and isolated window actions:

```sh
./scripts/run-preview.sh
./scripts/run-preview-incognito.sh
```

To build a macOS app bundle:

```sh
./scripts/bundle-preview-macos.sh
open target/preview-bundle/DevBrowserPreview.app
```

This preview uses the native OS WebView through Wry. It is not the final Chromium/CEF architecture, but it gives us an immediately usable app window for testing product flow and session isolation UX. Tabs inherit the state of their parent window; there are no isolated tabs.
