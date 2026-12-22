# SC2 Helper

A desktop companion for StarCraft II. It reads your replays automatically, tracks your stats over
time, compares them with pro games, keeps notes on opponents and can read a build order aloud while you
play.

> Early test version. Expect rough edges, and please report anything odd.

## Features

- **Games**: every multiplayer replay you play, imported automatically as soon as it is saved, with
  opening tags (proxy, one base, cannon rush, …) for you and your opponent.
- **Game page**: timeline, economy charts, and your build compared with the planned one and with pros.
- **Trends**: workers, supply, spending, timings, Chrono Boost (Protoss) and inject uptime (Zerg) over
  time, per matchup.
- **Opponents**: history, notes and labels per player. When a game starts, the Live tab shows what you
  know about your opponent.
- **Reference**: point it at a folder of pro replays to use them as a benchmark.
- **Builds**: write or edit build orders (or save one from a replay); the Live tab picks one by matchup
  and speaks the steps on time.

## Installing (Windows)

1. Open the [Releases](https://github.com/LithianFI/SC2-Helper/releases) page and download the latest
   `SC2 Helper_x.y.z_x64-setup.exe`.
2. Run it. The build is not code-signed, so Windows SmartScreen will warn you: click
   **More info → Run anyway**.
3. Start **SC2 Helper** from the Start menu.

The installer fetches Microsoft Edge WebView2 if your Windows doesn't already have it (Windows 10/11
usually does).

## Getting started

- **Replays** are found automatically in `Documents\StarCraft II\Accounts\…\Replays\Multiplayer`
  (also under OneDrive). The first import of a large replay folder can take a minute.
- **Live tab**: keep SC2 Helper open while you play. It talks to the game through StarCraft II's
  built-in local Client API (`localhost:6119`); nothing is sent over the internet.
- **Builds** are stored as files in `%APPDATA%\dev.sc2helper.app\builds\<matchup>\`. An example PvZ
  build is included. Spoken cues use the Windows voice.
- **Stream card**: turn it on in Settings → Stream, copy the address shown there
  (`http://127.0.0.1:47119/` by default) and add it in OBS as a Browser Source. After each 1v1 a
  summary card shows on it for a few seconds; the rest of the time it is empty.
- **Your data** (game summaries, notes, settings) lives in `%APPDATA%\dev.sc2helper.app\`. Delete that
  folder to start over. Uninstalling the app does not remove it.

## Feedback

Open an [issue](https://github.com/LithianFI/SC2-Helper/issues) with what you did, what you expected
and what happened. A replay that shows the problem helps a lot.

---

## Building from source

Requirements:

- [Rust](https://rustup.rs/) (stable, 2024 edition, so 1.85 or newer)
- [Node.js](https://nodejs.org/) 24 and [pnpm](https://pnpm.io/) 12
- Tauri's system dependencies for your OS: see
  [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/). On Linux, spoken cues also need
  `speech-dispatcher` running.

```sh
cd app
pnpm install
pnpm tauri dev      # run in development mode
pnpm tauri build    # build an installer into target/release/bundle/
```

Checks:

```sh
cargo test -q
cargo clippy -q --all-targets
cd app && pnpm check
```

### Windows releases

The [Windows build](.github/workflows/windows-build.yml) workflow builds the installer on GitHub:

- **Manual run** (Actions → Windows build → Run workflow): the installer is attached to the run as a
  downloadable artifact.
- **Version tag**: push a tag like `v0.1.0` and the workflow creates a *draft* release with the
  installer attached. Review it and publish it on the Releases page.

Bump the version in `app/src-tauri/tauri.conf.json` (and the `Cargo.toml` files) before tagging.

### Layout

- `crates/`: Rust libraries: replay parsing (`sc2-parse`), analysis (`sc2-analysis`), SQLite store
  (`sc2-store`), replay discovery and watching (`sc2-library`), SC2 Client API (`sc2-live`), shared
  types (`sc2-model`).
- `app/`: the Tauri 2 desktop app; Svelte 5 + TypeScript front end in `app/src`, Rust back end in
  `app/src-tauri`.

## License

[MIT](LICENSE)
