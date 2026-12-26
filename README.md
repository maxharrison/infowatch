# Pebble

My Pebble watchfaces and apps.

| App | Description |
|---|---|
| [InfoWatch](apps/infowatch) | Weather, calendar and second-city watchface for Pebble Time 2. A fork of [ForecasWatch 2](https://github.com/mattrossman/forecaswatch2). |
| [Agent](apps/agent) | Prototype: record a question on the watch and send the audio to your own server. |

Each app lives in `apps/<name>` with its own `Makefile`. Run `nix develop` for the toolchain, then `make build` inside an app folder.
