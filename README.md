# AIQuota

**A tiny macOS menu bar app that keeps an eye on your AI subscription quotas and balances — OpenCode Go, Kimi, MiniMax, DeepSeek, and local GLM usage — with a scriptable JSON CLI included.**

macOS 菜单栏里的 AI 订阅额度监控工具：常驻菜单栏显示各家剩余额度/余额，点开面板看每个窗口的余量与重置倒计时；附带输出 JSON 的命令行工具 `aiquota-cli`。

<p align="center">
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/Swift-6-orange?style=flat-square&logo=swift" alt="Swift 6"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/platform-macOS%2026%2B-blue?style=flat-square&logo=apple" alt="macOS 26+"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="MIT License"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/version-1.0-informational?style=flat-square" alt="Version 1.0"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/github/stars/Shujun-Chen/AIQuota?style=flat-square&logo=github" alt="GitHub stars"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota/commits/main"><img src="https://img.shields.io/github/last-commit/Shujun-Chen/AIQuota?style=flat-square" alt="Last commit"></a>
</p>

English | [中文](README.zh-CN.md)

## Table of Contents

- [Why AIQuota](#why-aiquota)
- [Features](#features)
- [Providers](#providers)
- [Installation](#installation)
- [Quick Start](#quick-start)
- [Usage](#usage)
- [Configuration](#configuration)
- [How it works](#how-it-works)
- [Project layout](#project-layout)
- [FAQ](#faq)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License](#license)
- [Acknowledgements](#acknowledgements)

## Why AIQuota

AI coding subscriptions come with several rolling windows (5-hour, weekly, monthly) and sometimes credits. Checking each provider's console every time is tedious. AIQuota sits in your menu bar, shows the tightest remaining quota at a glance, and opens a panel with every window and its reset countdown.

It is written in plain Swift (SwiftUI + AppKit) with **no third-party dependencies** and built directly with `swiftc` — no Xcode project required.

## Features

- 🧭 **Menu bar resident** — `LSUIElement` app with no Dock icon; the menu bar label surfaces the lowest remaining quota.
- 📊 **Per-window breakdown** — each provider shows its windows (e.g. 5-hour / weekly / monthly) with remaining percentage and reset countdown; balance providers show an amount instead of a bar.
- ⏱ **Fresh on launch and on open** — refreshes immediately when the app starts, every 15 minutes afterwards, and whenever the panel is opened.
- 🖥 **Standalone JSON CLI** — `aiquota-cli` prints a single line of JSON with every displayed provider; one provider failing never hides the others.
- 🔐 **No secrets in source** — credentials are read at runtime from local config/credential files; nothing is hard-coded and nothing is sent anywhere except the providers' own endpoints.
- 🧱 **Zero dependencies** — only system frameworks (SwiftUI, AppKit, Foundation, SQLite3); builds with Command Line Tools.

## Providers

- **OpenCode Go** — reads the usage endpoint with a Bearer API key; shows remaining percentage for the 5-hour, weekly and monthly windows.
- **Kimi** — uses the Kimi Code desktop login (OAuth) or a locally configured API key; shows remaining percentage per window and the account display name.
- **MiniMax** — Coding Plan subscription usage plus the credits balance endpoint; shows subscription windows and credit balance.
- **DeepSeek** — account balance endpoint; shows the balance amount (no progress bar).
- **GLM (local usage only)** — no official remaining-quota API, so it reports token usage aggregated from a local SQLite database for the last 7 days and the last call time. It is labelled as local usage, not official quota.

The panel and the menu bar summary include OpenCode Go, Kimi, MiniMax and DeepSeek. GLM has no official remaining-quota API, so it is not in the panel; it is kept in source only as a local-usage estimate. OpenDesign is no longer displayed (its credentials expired).

## Installation

Requirements: macOS 26 or later (arm64), Xcode Command Line Tools with `swiftc` 6.4+.

```bash
git clone https://github.com/Shujun-Chen/AIQuota.git
cd AIQuota
bash build.sh
```

The script compiles and assembles `AIQuota.app` (ad-hoc signed) and builds the command-line tool, copying it to `~/.minimax/aiQuota/bin/aiquota-cli`.

Optional: set `AIQUOTA_SDK` to point at another SDK path (default `/Library/Developer/CommandLineTools/SDKs/MacOSX26.sdk`).

## Quick Start

```bash
bash build.sh
open AIQuota.app
```

Console output of the CLI (one JSON object per line):

```bash
~/.minimax/aiQuota/bin/aiquota-cli
# {"generatedAt":"2026-12-05T02:40:00Z","providers":[{...}]}
```

## Usage

### Menu bar app

Launch `AIQuota.app`; it stays in the menu bar. Click the label to open the panel: one row per provider with its remaining windows, reset countdown, balance text and any error message. Close the panel to return to the menu bar.

### CLI

```bash
aiquota-cli
```

Prints one JSON line:

| Field | Meaning |
|---|---|
| `generatedAt` | ISO 8601 UTC timestamp of the snapshot |
| `providers[]` | One entry per displayed provider, in a fixed order |
| `providers[].id` / `name` | Provider identifier and display name |
| `providers[].remaining` | Remaining percentage (or `null` when unavailable) |
| `providers[].amountText` | Balance amount text for amount-based providers |
| `providers[].subtitle` / `detailLines` | Human-readable summary lines |
| `providers[].error` | Failure reason, `null` if the fetch succeeded |
| `providers[].windows[]` | `id`, `label`, `remaining`, `resetsAt`, `resetText`, `displayText` |

A failing provider keeps its `id`/`name` and reports the reason in `error`; the others are unaffected.

## Configuration

AIQuota has no config file of its own. It reads credentials at runtime from local files (see `Sources/Credentials.swift`); paths are relative to your home directory:

- **OpenCode Go** — `~/.minimax/config.yaml`: `custom_provider.opencode-go.options.apiKey`
- **Kimi** — Kimi Code desktop credentials `~/.kimi-code/credentials/kimi-code.json`; or the `custom_provider.<slug>.options.apiKeys` list in `~/.minimax/config.yaml`, with an optional `~/.minimax/aiQuota/kimi.json` (`apiKeyId`, `labels`) to pick a key and show account names
- **MiniMax** — `~/.minimax/auth/prod/cn/mcode-public/auth.json`: `records.*.accessToken`
- **DeepSeek** — `~/.dsh/.credentials.yaml`: the `token` under `deepseek-account-platform/default`
- **OpenDesign** (not displayed) — `~/.minimax/aiQuota/opendesign.json`
- **GLM local usage** — `~/.minimax/v2/sqlite/runtime-state.sqlite`, table `local_runtime_token_usage`

Environment variables:

- `AIQUOTA_KIMI_PROVIDER` — Kimi provider block name in `config.yaml`. If unset, the app scans `custom_provider` for the first block whose `name` mentions Kimi, falling back to `provider-kimi`.
- `AIQUOTA_SDK` — SDK path used by `build.sh`.

These paths follow one particular local toolchain layout; to use your own accounts, place the credential files at the same locations or edit the paths in `Credentials.swift`. A missing credential only affects that provider.

## How it works

- `QuotaStore` holds the snapshots and schedules a refresh on launch, every 15 minutes, and when the panel opens.
- `Providers` fetches each provider concurrently and converts the responses into a common `Snapshot` / `QuotaWindow` model.
- `MenuBarLabel` renders the menu bar title from the lowest remaining quota; `PanelView` renders the detail panel.
- `Credentials` only reads files — it never writes or stores secrets.
- `SourcesCLI/main.swift` is a separate entry point that reuses the same models, credentials and providers and serialises the result as one JSON line.

## Project layout

```text
Sources/              Menu bar app (SwiftUI)
  App.swift           Entry point: MenuBarExtra
  MenuBarLabel.swift  Menu bar title and icon
  PanelView.swift     Panel UI
  QuotaStore.swift    State + 15-minute refresh timer
  Providers.swift     Per-provider fetch logic
  Credentials.swift   Credential file readers (no secrets in source)
  Models.swift        Data model
  Formatters.swift    Number / time formatting
SourcesCLI/           Standalone CLI entry point (aiquota-cli)
Info.plist            App metadata (LSUIElement, no Dock icon)
build.sh              Build and packaging script
```

## FAQ

**Do I need Xcode?** No. Command Line Tools are enough; `build.sh` calls `swiftc` directly and assembles the `.app` bundle by hand.
**Why is a provider showing an error?** Its credential file is missing, expired or the provider changed its private endpoint. The error text is shown in the panel and in the CLI's `error` field; other providers keep working.
**Why is a number an amount instead of a percentage?** MiniMax credits and the DeepSeek balance are monetary/credit amounts, not quota windows, so they are displayed as text.
**Is my data sent anywhere?** Only to the providers' own endpoints using your own credentials. There is no analytics, server or telemetry.
**Why is OpenDesign missing?** It is no longer displayed; only OpenCode Go, Kimi, MiniMax and DeepSeek are shown.

## Roadmap

Ideas, not commitments:

- [ ] User-editable credential paths and a settings window
- [ ] Optional notifications when a window drops below a threshold
- [ ] Pluggable provider definitions
- [ ] Homebrew cask packaging

## Contributing

Issues and pull requests are welcome. Keep changes small and verifiable: run `bash build.sh` and `~/.minimax/aiQuota/bin/aiquota-cli` before opening a PR, never commit real keys or tokens, and keep the CLI JSON shape backward-compatible. Contributions are licensed under MIT.

## License

[MIT](LICENSE) © 2026 heyMerlin. Not affiliated with any provider; all product names and trademarks belong to their respective owners.

## Acknowledgements

- Apple [SwiftUI](https://developer.apple.com/documentation/swiftui), [AppKit](https://developer.apple.com/documentation/appkit) and [MenuBarExtra](https://developer.apple.com/documentation/swiftui/menubarextra).
- The providers whose usage endpoints are queried — OpenCode, Kimi, MiniMax, DeepSeek, OpenDesign — for their public APIs.
