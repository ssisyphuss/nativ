# Nativ

A lightweight macOS menu bar app for instant Korean↔English translation and English naturalness review.

Select text anywhere, press a shortcut, and get results in a floating popup — no context switching needed.

## Features

- **Translate**: Select Korean text → get natural English translation (streaming, real-time)
- **Review**: Select English text → get a naturalness score (0-10) with improvement suggestions
- **Global Shortcut**: Works system-wide from any app (default: `Cmd+Shift+T`)
- **Tray App**: Lives in your menu bar, no dock icon

## Quick Start

### Prerequisites
- macOS
- [Node.js](https://nodejs.org/) (v18+)
- [Rust](https://rustup.rs/)
- OpenAI API key

### Install & Run

```bash
npm install
npm run tauri dev
```

### Setup
1. Click the tray icon → **Settings**
2. Enter your OpenAI API key
3. (Optional) Change shortcut, tone, or English variant

## Usage

1. Select text in any app
2. Press `Cmd+Shift+T`
3. A popup appears with the result:
   - **Korean text** → English translation (streams in real-time)
   - **English text** → Naturalness score + suggestions
4. Click **Copy** to copy the result, or **Done** to dismiss

## Build

```bash
npm run tauri build
```

The built `.app` will be in `src-tauri/target/release/bundle/macos/`.

## Tech Stack

- [Tauri 2](https://v2.tauri.app/) (Rust backend + web frontend)
- OpenAI API (`gpt-4.1-nano`)
- Vanilla JS / HTML / CSS
