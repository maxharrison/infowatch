# Agent

Ask your own server a question from a Pebble Time 2. Recording starts when the app opens. Tap the screen or press Select to send it, or press Back to cancel.

This is a prototype: the server gets the audio, and the watch only shows whether it was sent.

## How it works

1. The watch (`src/watch`, Rust) streams the microphone to the phone.
2. The phone (`src/pkjs/index.js`) wraps the audio in a WAV file (16 kHz, 16-bit, mono) and uploads it.
3. The watch shows whether the server accepted it. If it did, the app closes.

A recording is sent by itself after 60 seconds. If a notification interrupts it, you can still send what was recorded.

## Server

The app sends `POST` to the address on its settings page, with the WAV file as the body and `Authorization: Bearer <token>`. Any 2xx status means the server accepted it, and 401 means the token is wrong.

The settings page also sets whether the watch buzzes before it records. A change applies the next time the app opens.

The address and token are entered on the settings page and kept on the phone. Do not put them in this repo. The Pebble app asks for permission the first time the app contacts a new server, and that first upload fails.

## Development

Needs firmware 4.44.3 and Pebble app 2.0.0 or later. Run these inside `nix develop`:

```bash
make build
make test-server                                     # saves recordings to build/recordings; the token is "test"
pebble install --emulator emery
pebble emu-app-config --emulator emery               # address: http://127.0.0.1:8123/agent
pebble emu-mic --emulator emery --file question.wav  # speak
```
