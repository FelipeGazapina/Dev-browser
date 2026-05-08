# Architecture

```txt
DevBrowser App
  Rust shell
  Window manager
  Shortcut manager
  Session manager
  Browser adapter

Chromium/CEF
  Browser windows
  Request contexts
  DevTools
  Storage/cache/cookie isolation
```

## Session Model

Normal windows use a persistent profile path:

```txt
<app-data>/normal
```

Isolated anonymous windows use one temporary profile path per window:

```txt
<tmp>/devbrowser-poc/isolated/<session-id>
```

The CEF spike should map each isolated session to a distinct `RequestContext`.

## First Adapter Target

The first native browser adapter should prove:

- CEF initialization from Rust.
- A native browser window.
- `RequestContextSettings.cache_path` per isolated session.
- DevTools opening from each browser host.
- Cleanup when the last window for an isolated session closes.

