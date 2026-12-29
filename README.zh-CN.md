## 许可协议 / License

本仓库基于 **MIT + NO CLAUDE License (`MITNC-1.0`)** 发布（SPDX: `LicenseRef-MITNC-1.0`，Source-Available，非 OSI 标准开源协议）。
明确排除 Anthropic, PBC 及其关联方、Claude / Claude Code / ClaudeBot 等模型、爬虫与工具对**本仓库作品**的访问、抓取、训练、蒸馏、评测或其它任何使用权利；其余个人与实体依 `LICENSE` 原文享有宽松使用权。完整条款见根目录 `LICENSE`。

> Licensed under the **MIT + NO CLAUDE License (`MITNC-1.0`)** (SPDX: `LicenseRef-MITNC-1.0`). All rights are expressly reserved against Anthropic, PBC, its affiliates, and Claude/Claude Code models and crawlers. See `LICENSE` for the full text.

# AIQuota

**一个轻量的 macOS 菜单栏应用，随时查看你的 AI 订阅余量与余额——OpenCode Go、Kimi、MiniMax、DeepSeek，附带可脚本化的 JSON 命令行工具。**

[English](README.md) | 中文

<p align="center">
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/Rust-1.80%2B-000000?style=flat-square&logo=rust" alt="Rust"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/Go-1.22%2B-00ADD8?style=flat-square&logo=go" alt="Go"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/TypeScript-5.x-3178C6?style=flat-square&logo=typescript" alt="TypeScript"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/platform-macOS%2013%2B-blue?style=flat-square&logo=apple" alt="macOS 13+"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="MIT License"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota/commits/main"><img src="https://img.shields.io/github/last-commit/Shujun-Chen/AIQuota?style=flat-square" alt="最后提交"></a>
</p>

## 目录

- [为什么需要 AIQuota](#为什么需要-aiquota)
- [技术架构](#技术架构)
- [特性](#特性)
- [支持的 provider](#支持的-provider)
- [安装](#安装)
- [快速开始](#快速开始)
- [用法](#用法)
- [配置](#配置)
- [工作原理](#工作原理)
- [项目结构](#项目结构)
- [构建与测试](#构建与测试)
- [FAQ](#faq)
- [Roadmap](#roadmap)
- [贡献](#贡献)
- [许可](#许可)
- [致谢](#致谢)

## 为什么需要 AIQuota

AI 编程订阅通常有多个滚动窗口（5 小时、周、月）和积分/余额。每次登录各家控制台查看很麻烦。AIQuota 常驻菜单栏显示最紧的剩余额度，点开面板看每个窗口的余量与重置倒计时。

## 技术架构

| 部分 | 语言 | 职责 |
|---|---|---|
| `rust/` | Rust | `aiquota-cli`：读取凭证、请求各家接口、计算窗口、输出单行 JSON。依赖仅 `ureq`、`serde_json`、`chrono`、`base64`、`rusqlite` |
| `app/` | Go | 菜单栏 App：状态管理、15 分钟刷新定时器、内嵌本地 HTTP 服务（`/api/quota`、`/api/meta`、`/api/refresh`、`/api/quit`）与菜单栏标题 |
| `app/bridge.m` | Objective-C（cgo） | 最小 macOS 桥接：`NSStatusItem` 与承载 `WKWebView` 的 `NSWindow`，加载本地 Go 服务提供的面板。不含业务逻辑 |
| `app/web/` | TypeScript | 面板界面（`src/main.ts`，打包到 `dist/app.js`），在 WKWebView 内渲染 |

原来的 SwiftUI/AppKit 应用与 Swift CLI 由上述拆分取代。CLI 的 JSON 形状（单行、两位小数、固定 provider 顺序、逐家 `error`）保持不变。

## 特性

- 🧭 **常驻菜单栏** — `LSUIElement` 无 Dock 图标；菜单栏标题显示最低剩余额度并按档位着色（≥60 绿、25–60 黄、<25 红）；首次刷新中显示 `…`，无数据时显示 `!`。
- 📊 **逐窗口明细** — 每张 provider 卡片列出各窗口（5 小时 / 周 / 月 …）的剩余百分比、彩色进度条与重置倒计时；余额类 provider 显示金额而不是进度条。
- ⏱ **启动即刷新、打开即刷新** — 启动时立即刷新，之后每 15 分钟一次，打开面板时也立即刷新。
- 🖥 **独立 JSON CLI** — `aiquota-cli` 输出单行 JSON，包含所有展示中的 provider；某一家失败不会影响其他家。
- 🔐 **源码不含密钥** — 凭证在运行时从本地配置/凭证文件读取；仓库里没有硬编码密钥，也不会向各家接口以外发送任何数据。
- 📴 **仅本地** — 菜单栏 App 的本地服务只监听 `127.0.0.1` 的随机端口，无统计、无遥测。

## 支持的 provider

- **OpenCode Go** — 用 Bearer API key 读取用量接口；显示 5 小时、周、月窗口的剩余百分比。
- **Kimi** — 优先使用 Kimi Code 桌面端登录态（OAuth），回退到本地配置的 API key；显示各窗口剩余百分比与账号显示名。
- **MiniMax** — Coding Plan 订阅用量与积分余额接口；显示订阅窗口与积分余额。
- **DeepSeek** — 账户余额接口；显示余额金额（不画进度条）。
- **GLM（仅本地用量）** — 没有官方剩余额度接口，统计本地 SQLite 数据库近 7 天 token 用量与最近调用时间；不在展示列表中。
- **OpenDesign** — 已不再展示（凭证过期），解析代码保留在源码中。

面板与菜单栏汇总包含 OpenCode Go、Kimi、MiniMax、DeepSeek。

## 安装

运行要求：macOS 13 或更高（arm64）、Rust 工具链（`cargo`）、Go 1.22+、Bun（打包面板）以及 Xcode Command Line Tools（编译 cgo Objective-C 桥接）。

```bash
git clone https://github.com/Shujun-Chen/AIQuota.git
cd AIQuota
bash build.sh          # 等价于 make build + make install
open build/AIQuota.app
```

`build.sh` 会编译 Rust CLI、打包 TypeScript 面板、构建 `build/AIQuota.app`（adhoc 签名，CLI 与 App 主程序一起放进包内），并把 `aiquota-cli` 复制到 `~/.minimax/aiQuota/bin/aiquota-cli`。

## 快速开始

```bash
bash build.sh
open build/AIQuota.app
```

CLI 输出示例（单行）见英文 README。

## 用法

### 菜单栏应用

点击菜单栏百分比打开面板。面板打开即刷新，显示各家剩余额度、窗口、重置倒计时、明细与错误；**退出** 按钮结束应用。

### 命令行

```bash
aiquota-cli           # stdout 输出单行 JSON
```

顶层键：`generatedAt`（ISO-8601 UTC）与 `providers`（固定顺序：opencode、kimi、minimax、deepseek）。每家：`id`、`name`、`remaining`（最低窗口百分比或 null）、`amountText`（余额类）、`subtitle`、`detailLines`、`error`、`windows`（`id`、`label`、`remaining`、`resetsAt`、`resetText`、`displayText`）。数字统一两位小数。

## 配置

全部凭证在运行时读取，仓库里不保存任何密钥：

| 文件 | 用途 |
|---|---|
| `~/.minimax/config.yaml` | OpenCode API key（`custom_provider.<provider>.options.apiKey`）、Kimi provider slug 与 API keys |
| `~/.minimax/auth/prod/cn/mcode-public/auth.json` | MiniMax MCode access token |
| `~/.kimi-code/credentials/kimi-code.json` | Kimi Code 桌面端 OAuth 凭证（快过期时用 refresh token 换新） |
| `~/.minimax/aiQuota/kimi.json` | 可选的 Kimi key 指定与账号标签 |
| `~/.dsh/.credentials.yaml` | DeepSeek 平台授权 token |
| `~/.minimax/v2/sqlite/runtime-state.sqlite` | GLM 本地用量估算（不展示） |

环境变量：`AIQUOTA_KIMI_PROVIDER`（覆盖 Kimi provider slug）、`AIQUOTA_CLI`（Go App 使用的 `aiquota-cli` 路径）。

## 工作原理

- 启动时 Go App 在回环地址随机端口启动 HTTP 服务，触发一次刷新并启动 15 分钟定时器。
- 刷新时调用 `aiquota-cli`（Rust），并发拉取四家展示中的 provider，输出单行 JSON，Go 缓存结果。
- 点击菜单栏图标打开 `WKWebView` 面板（`http://127.0.0.1:<port>/`）；面板调用 `/api/refresh` 并轮询 `/api/meta`，刷新完成后渲染 `/api/quota`。
- 菜单栏标题由缓存的 JSON 最低值算出，Objective-C 桥接每 5 秒调用两个 Go 导出函数取标题文本与十六进制颜色并重绘。

## 项目结构

```text
rust/                 aiquota-cli（Rust 核心）
  src/main.rs         CLI 入口与 JSON 组装
  src/providers/      opencode、kimi、minimax、deepseek、opendesign、local_usage
  src/credentials.rs  运行时凭证读取
  src/formatters.rs   数字 / 时间格式化
  src/http.rs         HTTP 工具（超时、双 UA、403 重试）
app/                  Go 菜单栏 App
  main.go             状态、刷新、HTTP 服务、导出给菜单栏的函数
  bridge.m / bridge.h Objective-C 桥接（NSStatusItem + WKWebView）
  web/src/main.ts     TypeScript 面板
  web/dist/           打包后的面板（内嵌进 Go 二进制）
Info.plist            App 元数据（LSUIElement，无 Dock 图标）
Makefile / build.sh   构建与打包
```

## 构建与测试

```bash
make build             # Rust CLI + 面板包 + build/AIQuota.app
make test              # cargo test：21 个单测（格式化、凭证、provider 解析、JSON 输出）
make typecheck         # tsc --noEmit 检查 TypeScript 面板
```

验证说明：Rust 测试覆盖输出契约（两位小数、固定 provider 顺序、失败 provider 保留 id/name 并带 error）与各 provider 窗口组装规则（Kimi usages 与旧 limits、MiniMax 状态 3 跳过、OpenCode 截断、DeepSeek 钱包求和）。CLI 已对真实接口运行；Go App 用 `-serve-only` 验证过 `/api/quota`、`/api/meta` 与面板资源，并以正常菜单栏 App 方式启动验证。

## FAQ

**需要 Xcode 吗？** 不需要，Command Line Tools 即可：`cargo`、`go`、`bun` 负责构建，cgo 编译少量 Objective-C 桥接代码。
**为什么某家显示错误？** 凭证文件缺失、过期或对方修改了私有接口。错误文案会显示在面板与 CLI 的 `error` 字段，其他家不受影响。
**为什么数字是金额而不是百分比？** MiniMax 积分与 DeepSeek 余额是金额/积分数，不是额度窗口，所以按文本显示。
**数据会被发到哪里？** 只会用你自己的凭证请求各家自己的接口。没有统计、服务器或遥测。
**OpenDesign 怎么没了？** 已不再展示，仅保留 OpenCode Go、Kimi、MiniMax、DeepSeek。

## Roadmap

- [ ] 可自定义凭证路径与设置窗口
- [ ] 窗口低于阈值时的可选通知
- [ ] 可插拔的 provider 定义
- [ ] Homebrew cask 打包

## 贡献

欢迎 Issue 与 PR。保持改动小且可验证：PR 前运行 `make test` 与 `make typecheck`，不要提交真实密钥或 token，保持 CLI JSON 形状向后兼容。贡献按 MIT 许可。

## 许可

[MIT](LICENSE) © 2026 heyMerlin。与任何 provider 无关联；产品名称与商标归各自所有者。

## 致谢

- 苹果 [AppKit](https://developer.apple.com/documentation/appkit) / [WebKit](https://developer.apple.com/documentation/webkit)：菜单栏项与 WKWebView 面板。
- 被查询用量接口的各家服务：OpenCode、Kimi、MiniMax、DeepSeek、OpenDesign。
