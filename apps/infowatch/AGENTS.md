## Dev Iteration Flow

After you've added a feature run `make build` (or `scripts/build.sh`) to verify it builds. `mise` is no longer used — the toolchain is provisioned in the env and tasks live in the `Makefile` / `scripts/`.

Locally, run commands inside `nix develop` (see `flake.nix`). It provides pebble-tool, Node, rustup and libclang on macOS and Linux. On macOS the SDK bundles its own ARM GCC and `qemu-pebble`; the flake works around `qemu-pebble` expecting Homebrew's libpng.

If you need runtime logs, `scripts/install-emulator.sh --logs` runs it in an emulator and prints logs to the terminal. The process stays alive until the emulator is closed.

### Building in web / remote sessions

The web/remote environment now has **full internet access** and is provisioned with the ARM toolchain at startup, so **you can build locally.** `mise` itself is **not** installed (and `mise.run` is still proxy-blocked) — you don't need it. Use the `pebble` CLI / `scripts/*.sh` directly.

Expected environment (provisioned before the session starts):

- `arm-none-eabi-gcc` + binutils + newlib via apt. The Pebble SDK does **not** bundle its own ARM toolchain — it shells out to this system one, so it must be present.
- `pebble-tool` installed via **pipx** (`pipx install pebble-tool==5.0.38`). Install it with pipx, **not** system `pip` — system pip fails building the `pyqrcode` dependency against Debian's patched setuptools.
- The pinned Pebble SDK pre-downloaded: `yes | pebble sdk install 4.17` (the version in `pebble-sdk-version`).
- Rust via **rustup** (`curl https://sh.rustup.rs -sSf | sh -s -- -y --profile minimal`), with `~/.cargo/bin` on `PATH`. `rust-toolchain.toml` makes rustup fetch the stable toolchain and the Pebble targets on first build. Building `pebble-sdk` runs bindgen, so the host also needs a C compiler and libclang.
- Node.js + `npm install` (TypeScript and SWC for PebbleKit JS).

To build: run `scripts/build.sh` (activates the pinned SDK, prepares the fixture, typechecks and compiles the TypeScript, runs `pebble build`). `pebble build` runs `cargo build` for the watch app, links it, and writes `build/infowatch.pbw`. If `pebble` or `cargo` isn't on `PATH`, add `export PATH="$HOME/.local/bin:$HOME/.cargo/bin:$PATH"`.

If the toolchain is somehow missing (e.g. the startup provisioning didn't run), the install commands above are the recovery path; a **SessionStart hook** running them is a reasonable local loop. A push to `main` builds and publishes to the Pebble appstore (`.github/workflows/publish.yml`), and nothing compiles on other branches, so verify builds locally before merging.

## Project layout

- `src/watch/` — the watch app, in Rust (`no_std`) on the [`pebble-sdk`](https://codeberg.org/pebble-rust/pebble-sdk) crate. Cargo builds it as a static library (`Cargo.toml`, `.cargo/config.toml`); `wscript` runs cargo once per platform and links the result.
  - `lib.rs` (entry point), `message.rs` (AppMessage in/out), `storage.rs` (persist keys), `config.rs` (Clay settings blob), `clock.rs` (time/battery, with fixture overrides), `gfx.rs` + `system.rs` (the only `unsafe`: raw Pebble APIs `pebble-sdk` does not wrap yet), `ui/` (one module per layer).
- `src/c/resources.c` — tiny shim re-exporting bitmap resource IDs (the SDK only emits them as a C enum).
- `src/pkjs/` — the phone side (PebbleKit JS) in TypeScript. `scripts/build-pkjs.js` compiles each `.ts` to an ES5 `.js` beside it (gitignored); `npm run typecheck` runs `tsc`.

## Rust build gotchas

- **`time_t` is `i32`** on Pebble. Keep timestamps as `sys::time_t` and avoid 64-bit division (it pulls in helpers that cost RAM).
- **No `format!`** — it crashes on the watch. Use `pebble_sdk::fmt!` (ufmt) and wrap text for C APIs in a `CString`.
- **Message keys** come from `build/js/message_keys.json`, which `wscript` writes from `package.json` before cargo runs; `message_keys!` reads it at compile time. Running `cargo build` by hand before any `pebble build` fails for that reason.
- **Window load handlers run inside `APP.show`** — don't call `APP.set_tick_handler`, `set_message_handler` or `show` from them.
- **Fixtures and memory logging** reach Rust as compile-time env vars (`FCW2_FIXTURE_*`, `FCW2_ENABLE_MEMORY_LOGGING`, read with `option_env!`); `wscript` sets them from `FIXTURE` / `ENABLE_MEMORY_LOGGING`.
- Run `cargo clippy --release` and `cargo fmt` before committing; `pebble build` does not run them.

## Platform coverage

The build now targets **emery** only (Pebble Time 2, 200x228 screen) — see `targetPlatforms` in `package.json`. The other platforms (`aplite`, `basalt`, `diorite`, `flint`, all rectangular 144x168) are no longer built. Layout code still branches on `ui::EMERY` (a `const` from `Platform::current()`, the Rust form of `PBL_PLATFORM_EMERY`); the non-emery 144x168 layout is retained so the code can target those platforms again if the list is restored. `wscript` maps each platform to its Rust target (`RUST_TARGETS`).

## Adding a setting or weather field (end-to-end plumbing)

These features thread through several files. Miss one and it silently no-ops. Follow the whole chain:

**A Clay config setting** (user-facing option):
1. `src/pkjs/clay/config.ts` — add the UI control (`messageKey`).
2. `src/pkjs/index.ts` — add a default in `getDefaultClaySettings()` and send it in `sendClaySettings()` (as a `CLAY_*` key).
3. `package.json` — add the `CLAY_*` key to `pebble.messageKeys`.
4. `src/watch/message.rs` — read the value in `receive_settings` and set it on the `Config`. Treat new keys as optional rather than adding them to the required set, so older payloads still parse.
5. `src/watch/config.rs` — add the field to `Config` and `Config::DEFAULT`, and to `encode`/`decode`. `Config` is persisted as a fixed byte layout (matching the old C struct), so **append new fields at the END** for backward compatibility with configs written before the field existed.

**A weather data field** (fetched, shown on the watch):
1. `package.json` — add the message key.
2. `src/pkjs/weather/*.ts` — set it on the provider in `withProviderData` (per provider), and include it in `getPayload()` in `provider.ts`. Use a sentinel (e.g. `-1`) for "not supplied" so the watch can hide it.
3. `src/watch/message.rs` — read + persist it in `receive_weather` (optional; handle it missing).
4. `src/watch/storage.rs` — add a persist key, get/set, and a default in `init`.
5. Render it in the relevant `src/watch/ui/` module.

**Fixtures** (`fixtures/*.json`, selected via `FIXTURE=<name>`): carry `claySettings` and `weather` blocks for emulator testing. Wire new weather fields through `getFixtureWeatherPayload()` in `index.ts`; unknown fields pass through the `prepare-fixture.js` normalizer untouched.

## Pebble SDK API docs

The Pebble C API is **not in your training data** — look it up before writing any SDK call you aren't certain of. The Rust app uses it through `pebble-sdk`: prefer its safe wrappers (source: `~/.cargo/git/checkouts/pebble-sdk-*`, or codeberg), and fall back to `pebble_sdk::sys::*` (bindgen'd C API, same names as the docs) inside `gfx.rs`/`system.rs` for anything unwrapped.

- Primary docs: `https://developer.repebble.com` (Core Devices / RePebble). Community mirror fallback if a page is missing: `https://developer.rebble.io`.
- The C API lives at `/docs/c/{Module}/{Submodule}/`. **Fetch the submodule page, not a symbol anchor** — the full page carries the related types/enums you'll also need. Symbols are anchor-linked as `/docs/c/{Module}/{Submodule}/#{SymbolName}`.
- Guides (tutorial-style): `/guides/`. PebbleKit JS (phone-side): `/docs/pebblekit-js/`. Rocky (JS on watch): `/docs/rockyjs/`.

C module tree (submodule = the page to fetch):

- **Foundation/** — App, App_Communication, App_Glance, AppMessage, AppSync, AppWorker, DataLogging, DataStructures (UUID), Dictation, Dictionary, Event_Service (AccelerometerService, AppFocusService, BatteryStateService, CompassService, ConnectionService, HealthService, TickTimerService, TouchService), Exit_Reason, Internationalization, Launch_Reason, Logging, Math, Memory_Management, Platform, Resources (File_Formats), Rocky, Storage, Timer, Wakeup, Wall_Time, WatchInfo, Alloy
- **Graphics/** — Draw_Commands, Drawing_Paths, Drawing_Primitives, Drawing_Text, Fonts, Graphics_Context, Graphics_Types (Color_Definitions)
- **User_Interface/** — Animation (PropertyAnimation), Clicks, Layers (ActionBarLayer, BitmapLayer, MenuLayer, RotBitmapLayer, ScrollLayer, SimpleMenuLayer, StatusBarLayer, TextLayer), Light, Preferences, Speaker, UnobstructedArea, Vibes, Window (ActionMenu, NumberWindow), Window_Stack
- **Worker/**, **Standard_C/** (Format, Locale, Math, Memory, String, Time)

Quick routing: drawing → `Graphics/Drawing_Primitives/` or `Graphics/Graphics_Context/`; text → `Graphics/Drawing_Text/` or `User_Interface/Layers/TextLayer/`; time/date → `Foundation/Wall_Time/` or `Standard_C/Time/`; battery → `Foundation/Event_Service/BatteryStateService/`; buttons → `User_Interface/Clicks/`; persistent storage → `Foundation/Storage/`.

Caveats: heap is ~24KB — avoid dynamic-allocation patterns that would be fine on a normal system; `APP_LOG` is the logger, not printf; all UI runs on the main app task (AppWorker is a separate background task); PebbleKit JS is ECMAScript 5.1 only; use `ui::EMERY`, `ui::COLOR` and `ui::if_color` (the Rust forms of the `PBL_*` macros) for platform differences.

## Debugging

- Rust: `pebble_sdk::debug!("msg {}", value)` (also `info!`, `warn!`, `error!`)
- Heap probes: use `crate::mem_log!("tag")` for dev-only `MEM|...` logs around lifecycle and redraw checkpoints (compiled out unless `ENABLE_MEMORY_LOGGING=1`).
- JS: `console.log("msg")`

## Pebble Memory Tips

- Lazy-load bitmaps and destroy them when they are not needed to keep startup and steady-state heap usage low (`gfx::LazyBitmap`).
- Prefer drawing directly in an update proc over creating extra layer objects when a simple render path is enough.
- If a UI element only exists to paint pixels, keep it as light as possible instead of modeling it as a full layer.
- Avoid floating-point math and 64-bit division in watch-side code, prefer integer multiply-before-divide so linked software math helper code doesn't consume heap. See #163.

## Code Conventions

- PebbleKit JS is TypeScript (`strict`). It is compiled down to ES5, but the runtime has no ES2015+ library: don't use `Promise`, `Map`, `Object.assign`, `Array.prototype.includes`, etc. (`tsconfig.json` only exposes the ES5 lib, so `npm run typecheck` catches most of these).
- Prefer `Boolean(value)` over `!!value` in new/edited code for readability.
- When branching on `EMERY`, add a brief `emery:` comment explaining the Emery-specific behavior.
- Keep `unsafe` inside `gfx.rs`/`system.rs` (plus raw update procs, which only wrap their context with `Gfx::from_raw`); UI modules stay safe Rust.

## Code Review

- Focus on correctness, regressions, security, performance, and missing tests.
- Skip pure style/naming/comment nits unless they affect behavior or maintainability.
- Check previous PR comments so you're not being overly pedantic.
