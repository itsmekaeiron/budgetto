# Budgetto

Answers "How much can I still spend until payday?" for people in the Philippines paid twice a month, with a ledger that proves the number.

- Windows first, fully offline: no account, ads, analytics or bank logins
- Tauri 2, one Rust core, Vue 3 with TypeScript, SQLite

"Budgetto" is a working name.

## Working on the app

Needs Rust, Node 24 and the WebView2 runtime (part of Windows 11).

| To | Run |
| --- | --- |
| Open the app while editing | `npx tauri dev` |
| Test the money rules | `cargo test -p budgetto-core` |
| Check colour contrast | `npm run contrast` |
| Build for the window tests | `npm run e2e:build` |
| Test the real window | `npm run e2e` |
| Screenshot every state | `npm run shots` (saved in `e2e/shots`) |

The name, app ID and version live in `src-tauri/tauri.conf.json`. The logo is `brand/logo.svg`;
after changing it, run `npx tauri icon brand/logo.svg`. Change the app ID only before the first
release: it decides which folder the records are kept in.

Tests and screenshots use made-up records in a temporary folder.
