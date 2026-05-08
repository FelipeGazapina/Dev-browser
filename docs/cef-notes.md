# CEF Notes

The Rust crate target for the spike is `cef`.

Useful references:

- https://docs.rs/cef/latest/cef/
- https://docs.rs/download-cef/latest/download_cef/
- https://chromiumembedded.github.io/cef/general_usage.html

The spike should use one CEF request context for each isolated anonymous session. For the initial proof, a temporary cache path per session is preferable because it is easy to inspect and debug. After validation, we can evaluate fully in-memory incognito contexts.

Current repo state:

- `devbrowser-app` has optional `cef` and `download-cef` dependencies behind the `cef-spike` feature.
- `cef_adapter.rs` defines the browser adapter boundary used by the rest of the app.
- The feature-enabled adapter links the crates and compiles with `cargo check -p devbrowser-app --features cef-spike`.
- Native CEF window initialization is still the next implementation step.

macOS prerequisites installed for this repo:

```sh
brew install rustup-init cmake ninja
```

Open question for the spike:

- Whether we use the `cef` crate directly or start from a minimal maintained example and adapt it into `crates/devbrowser-app`.
