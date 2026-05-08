# DevBrowser Briefing

DevBrowser is a developer-first browser for testing multi-account, multi-role, and multi-tenant workflows without juggling several browsers or profiles.

## Product Thesis

Developers frequently need to test the same product as different users at the same time: admin, member, guest, customer, staging account, production account. Existing incognito modes are not enough because they usually share one temporary private session across all private windows.

DevBrowser makes isolated temporary sessions a first-class workflow.

## MVP Positioning

Built with a Rust app shell and Chromium through CEF for compatibility. The first product promise is not a new rendering engine; it is a faster developer workflow around session isolation.

## Core Feature

`Cmd/Ctrl + Shift + A` opens a new isolated anonymous window.

Each isolated anonymous window owns:

- cookies
- localStorage
- sessionStorage
- IndexedDB
- Cache API
- service worker state
- Chromium request context
- temporary cache/storage path

When the window closes, the session state is deleted.

## Future Direction

Servo remains a research track after the Chromium MVP validates the product and workflow.

