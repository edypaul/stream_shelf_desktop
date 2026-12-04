# StreamShelf

A Windows desktop app (Tauri 2 + React) for discovering, checking, organizing, and playing
legally accessible free-to-watch live TV streams.

- Product specification: [docs/StreamShelf_Product_Specification.md](docs/StreamShelf_Product_Specification.md)
- Project principles: [.specify/memory/constitution.md](.specify/memory/constitution.md)
- Feature specs, plans, and tasks: [specs/](specs/) (Spec Kit, spec-driven development)

## Prerequisites (Windows 10 1809+ / 11)

- Node.js 20+ and npm
- Rust stable with the MSVC toolchain: `rustup default stable-msvc`, plus
  `rustup component add clippy rustfmt`
- Visual Studio 2022 Build Tools with the "Desktop development with C++" workload
- WebView2 runtime (preinstalled on Windows 11)

## Development

```powershell
npm install
npm run tauri dev      # run the desktop app with hot reload
npm run tauri build    # build a release bundle
```

## Quality gate

Run all of these before a phase is considered done:

```powershell
cargo fmt --manifest-path src-tauri/Cargo.toml --check
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
npm run check          # = npm run lint && npm run typecheck && npm test
```

`cargo test` regenerates the TypeScript bindings in `src/lib/bindings/`; afterwards
`git status` must show no changes there.

## Local data

All data is stored locally:

- Database: `%APPDATA%\dev.streamshelf.desktop\streamshelf.db`
- Logs: `%LOCALAPPDATA%\dev.streamshelf.desktop\logs\`

The exact data folder is shown in **Settings → About & diagnostics**.

To reset all local data, quit the app and delete the `%APPDATA%\dev.streamshelf.desktop\`
folder. The app recreates it on the next launch.

## Troubleshooting

- **"Your data could not be opened" screen**: the database file is damaged or was written by a
  newer version of StreamShelf. The app never modifies or deletes it automatically. Update the
  app, or move the file out of the data folder to start fresh.
- **`link.exe` not found when building**: install the Visual Studio Build Tools C++ workload and
  open a new terminal.
- **Port 1420 in use**: another `tauri dev`/Vite instance is running; stop it first.
