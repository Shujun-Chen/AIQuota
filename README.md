## 许可协议 / License

本仓库基于 **MIT + NO CLAUDE License (`MITNC-1.0`)** 发布（SPDX: `LicenseRef-MITNC-1.0`，Source-Available，非 OSI 标准开源协议）。
明确排除 Anthropic, PBC 及其关联方、Claude / Claude Code / ClaudeBot 等模型、爬虫与工具对**本仓库作品**的访问、抓取、训练、蒸馏、评测或其它任何使用权利；其余个人与实体依 `LICENSE` 原文享有宽松使用权。完整条款见根目录 `LICENSE`。

> Licensed under the **MIT + NO CLAUDE License (`MITNC-1.0`)** (SPDX: `LicenseRef-MITNC-1.0`). All rights are expressly reserved against Anthropic, PBC, its affiliates, and Claude/Claude Code models and crawlers. See `LICENSE` for the full text.

# AIQuota

**A tiny macOS menu bar app that keeps an eye on your AI subscription quotas and balances — OpenCode Go, Kimi, MiniMax, DeepSeek — with a scriptable JSON CLI included.**

macOS 菜单栏里的 AI 订阅额度监控工具：常驻菜单栏显示各家剩余额度或余额，点开面板看每个窗口的余量与重置倒计时；附带输出 JSON 的命令行工具 `aiquota-cli`。

<p align="center">
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/Rust-1.80%2B-000000?style=flat-square&logo=rust" alt="Rust"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/Go-1.22%2B-00ADD8?style=flat-square&logo=go" alt="Go"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/TypeScript-5.x-3178C6?style=flat-square&logo=typescript" alt="TypeScript"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/platform-macOS%2013%2B-blue?style=flat-square&logo=apple" alt="macOS 13+"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="MIT License"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota/commits/main"><img src="https://img.shields.io/github/last-commit/Shujun-Chen/AIQuota?style=flat-square" alt="Last commit"></a>
</p>

English | [中文](README.zh-CN.md)

## Table of Contents

- [Why AIQuota](#why-aiquota)
- [Architecture](#architecture)
- [Features](#features)
- [Providers](#providers)
- [Installation](#installation)
- [Quick Start](#quick-start)
- [Usage](#usage)
- [Configuration](#configuration)
- [How it works](#how-it-works)
- [Project layout](#project-layout)
- [Building and testing](#building-and-testing)
- [FAQ](#faq)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License](#license)
- [Acknowledgements](#acknowledgements)

## Why AIQuota

AI coding subscriptions come with several rolling windows (5-hour, weekly, monthly) and sometimes credits. Checking each provider's console every time is tedious. AIQuota sits in your menu bar, shows the tightest remaining quota at a glance, and opens a panel with every window and its reset countdown.

## Architecture

| Part | Language | Role |
|---|---|---|
| `rust/` | Rust | `aiquota-cli`: credential lookup, provider HTTP calls, window computation and the single-line JSON output. Only direct dependencies: `ureq`, `serde_json`, `chrono`, `base64`, `rusqlite` |
| `app/` | Go | Menu bar app: state, 15-minute refresh timer, embedded local HTTP server (`/api/quota`, `/api/meta`, `/api/refresh`, `/api/quit`) and the menu bar title |
| `app/bridge.m` | Objective-C (cgo) | Minimal macOS bridge: `NSStatusItem` + an `NSWindow` with a `WKWebView` that loads the panel from the local Go server. No business logic |
| `app/web/` | TypeScript | Panel UI (`src/main.ts`, bundled to `dist/app.js`) rendered inside the WKWebView |

The SwiftUI/AppKit app and the Swift CLI were replaced by this split. The CLI JSON shape (one line, two-decimal numbers, fixed provider order, per-provider `error`) is unchanged.

## Features

- 🧭 **Menu bar resident** — `LSUIElement` app with no Dock icon; the menu bar title shows the lowest remaining quota, coloured by level (≥60 green, 25–60 yellow, <25 red); `…` while the first fetch is in flight and `!` when nothing came back.
- 📊 **Per-window breakdown** — each provider card lists its windows (5 小时 / 周 / 月 …) with remaining percentage, a colour-coded bar and a reset countdown; balance providers show an amount instead of a bar.
- ⏱ **Fresh on launch and on open** — refreshes immediately on launch, every 15 minutes afterwards, and whenever the panel is opened.
- 🖥 **Standalone JSON CLI** — `aiquota-cli` prints a single line of JSON with every displayed provider; one provider failing never hides the others.
- 🔐 **No secrets in source** — credentials are read at runtime from local config/credential files; nothing is hard-coded and nothing is sent anywhere except the providers' own endpoints.
- 📴 **Local only** — the menu bar app serves its panel on `127.0.0.1` with a random port; no analytics, no telemetry.

## Providers

- **OpenCode Go** — reads the usage endpoint with a Bearer API key; shows remaining percentage for the 5-hour, weekly and monthly windows.
- **Kimi** — uses the Kimi Code desktop login (OAuth) or a locally configured API key; shows remaining percentage per window and the account display name.
- **MiniMax** — Coding Plan subscription usage plus the credits balance endpoint; shows subscription windows and credit balance.
- **DeepSeek** — account balance endpoint; shows the balance amount (no progress bar).
- **GLM (local usage only)** — no official remaining-quota API, so it reports token usage aggregated from a local SQLite database for the last 7 days and the last call time. Not in the displayed set.
- **OpenDesign** — no longer displayed (credentials expired); its parser is kept in source for completeness.

The panel and the menu bar summary include OpenCode Go, Kimi, MiniMax and DeepSeek.

## Installation

Requirements: macOS 13 or later (arm64), Rust toolchain (`cargo`), Go 1.22+, Bun (for the panel bundle) and Xcode Command Line Tools (for the cgo Objective-C bridge).

```bash
git clone https://github.com/Shujun-Chen/AIQuota.git
cd AIQuota
bash build.sh          # make build + make install
open build/AIQuota.app
```

`build.sh` compiles the Rust CLI, bundles the TypeScript panel, builds the Go app into `build/AIQuota.app` (ad-hoc signed, CLI binary embedded next to the app binary) and copies `aiquota-cli` to `~/.minimax/aiQuota/bin/aiquota-cli`.

## Quick Start

```bash
bash build.sh
open build/AIQuota.app
```

Console output of the CLI (one JSON object per line):

```bash
~/.minimax/aiQuota/bin/aiquota-cli
# {"generatedAt":"2026-12-05T02:40:00Z","providers":[{...}]}
```

## Usage

### Menu bar app

Click the menu bar percentage to open the panel. The panel refreshes on open and shows each provider's remaining quota, windows, reset countdowns, details and errors; the **退出** button quits the app.

### CLI

```bash
aiquota-cli           # single line JSON on stdout
```

Top-level keys: `generatedAt` (ISO-8601 UTC) and `providers` (fixed order: opencode, kimi, minimax, deepseek). Each provider: `id`, `name`, `remaining` (lowest window %, or null), `amountText` (balance providers), `subtitle`, `detailLines`, `error`, `windows` (`id`, `label`, `remaining`, `resetsAt`, `resetText`, `displayText`). Numbers are printed with two decimals.

## Configuration

All credentials are read at runtime; nothing is stored in this repository. Paths follow the existing local tool layout:

| File | Read for |
|---|---|
| `~/.minimax/config.yaml` | OpenCode API key (`custom_provider.<provider>.options.apiKey`), Kimi provider slug / API keys |
| `~/.minimax/auth/prod/cn/mcode-public/auth.json` | MiniMax MCode access token |
| `~/.kimi-code/credentials/kimi-code.json` | Kimi Code desktop OAuth token (refresh token exchanged when near expiry) |
| `~/.minimax/aiQuota/kimi.json` | optional Kimi key override and account labels |
| `~/.dsh/.credentials.yaml` | DeepSeek platform grant token |
| `~/.minimax/v2/sqlite/runtime-state.sqlite` | local GLM usage estimate (not displayed) |

Environment variables: `AIQUOTA_KIMI_PROVIDER` (Kimi provider slug override), `AIQUOTA_CLI` (path to `aiquota-cli` for the Go app).

## How it works

- On launch the Go app starts a loopback HTTP server on a random port, kicks off a refresh and starts a 15-minute timer.
- A refresh runs `aiquota-cli` (Rust), which concurrently fetches the four displayed providers and prints one JSON line; Go caches the output.
- Clicking the menu bar item opens the `WKWebView` panel at `http://127.0.0.1:<port>/`; the panel calls `/api/refresh` and polls `/api/meta` until the refresh finishes, then renders `/api/quota`.
- The menu bar title is derived from the cached JSON minimum and recoloured every 5 seconds by the Objective-C bridge, which calls two exported Go functions for the text and hex colour.

## Project layout

```text
rust/                 aiquota-cli (Rust core)
  src/main.rs         CLI entry and JSON assembly
  src/providers/      opencode, kimi, minimax, deepseek, opendesign, local_usage
  src/credentials.rs  runtime credential readers
  src/formatters.rs   number / time formatting
  src/http.rs         HTTP helper (timeouts, two UAs, 403 retry)
app/                  Go menu bar app
  main.go             state, refresh, HTTP server, exported menu functions
  bridge.m / bridge.h Objective-C bridge (NSStatusItem + WKWebView)
  web/src/main.ts     TypeScript panel UI
  web/dist/           bundled panel (embedded into the Go binary)
Info.plist            App metadata (LSUIElement, no Dock icon)
Makefile / build.sh   Build and packaging
```

## Building and testing

```bash
make build             # Rust CLI + panel bundle + build/AIQuota.app
make test              # cargo test: 21 unit tests (formatters, credentials, provider parsing, JSON output)
make typecheck         # tsc --noEmit on the TypeScript panel
```

Verification notes: the Rust tests cover the output contract (two-decimal numbers, fixed provider order, failed provider keeps id/name + error) and the provider window assembly rules (Kimi usages vs legacy limits, MiniMax status-3 skipping, OpenCode clamping, DeepSeek wallet summing). The CLI was run against the live endpoints; the Go app was checked in `-serve-only` mode (`/api/quota`, `/api/meta`, panel assets) and launched as a normal menu bar app.

## FAQ

**Do I need Xcode?** No, Command Line Tools are enough: `cargo`, `go` and `bun` do the building; cgo compiles the small Objective-C bridge.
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

Issues and pull requests are welcome. Keep changes small and verifiable: run `make test` and `make typecheck` before opening a PR, never commit real keys or tokens, and keep the CLI JSON shape backward-compatible. Contributions are licensed under MIT.

## License

[MIT](LICENSE) © 2026 heyMerlin. Not affiliated with any provider; all product names and trademarks belong to their respective owners.

## Acknowledgements

- Apple [AppKit](https://developer.apple.com/documentation/appkit) / [WebKit](https://developer.apple.com/documentation/webkit) for the menu bar item and the WKWebView panel.
- The providers whose usage endpoints are queried — OpenCode, Kimi, MiniMax, DeepSeek, OpenDesign — for their public APIs.
