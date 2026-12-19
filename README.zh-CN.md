# AIQuota

**一个轻量的 macOS 菜单栏应用，随时查看你的 AI 订阅余量与余额——OpenCode Go、Kimi、MiniMax、DeepSeek，以及本地 GLM 用量；附带可脚本化的 JSON 命令行工具。**

[English](README.md) | 中文

<p align="center">
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/Swift-6-orange?style=flat-square&logo=swift" alt="Swift 6"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/platform-macOS%2026%2B-blue?style=flat-square&logo=apple" alt="macOS 26+"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota/blob/main/LICENSE"><img src="https://img.shields.io/badge/license-MIT-green?style=flat-square" alt="MIT License"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/badge/version-1.0-informational?style=flat-square" alt="版本 1.0"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota"><img src="https://img.shields.io/github/stars/Shujun-Chen/AIQuota?style=flat-square&logo=github" alt="GitHub stars"></a>
  <a href="https://github.com/Shujun-Chen/AIQuota/commits/main"><img src="https://img.shields.io/github/last-commit/Shujun-Chen/AIQuota?style=flat-square" alt="最后提交"></a>
</p>

## 目录

- [为什么需要 AIQuota](#为什么需要-aiquota)
- [特性](#特性)
- [支持的 provider](#支持的-provider)
- [安装](#安装)
- [快速开始](#快速开始)
- [用法](#用法)
- [配置](#配置)
- [工作原理](#工作原理)
- [项目结构](#项目结构)
- [FAQ](#faq)
- [Roadmap](#roadmap)
- [贡献](#贡献)
- [许可](#许可)
- [致谢](#致谢)

## 为什么需要 AIQuota

AI 编程订阅通常有好几个滚动窗口（5 小时、周、月），有的还有积分/余额。每次都去各家控制台翻一遍很麻烦。AIQuota 常驻菜单栏，一眼看到最低的剩余额度，点开面板就能看每个窗口的余量与重置倒计时。

纯 Swift 实现（SwiftUI + AppKit），**无第三方依赖**，用 `swiftc` 直接编译，不需要 Xcode 工程。

## 特性

- 🧭 **常驻菜单栏**：`LSUIElement` 应用，没有 Dock 图标；菜单栏标签直接显示当前最低的剩余额度（一个圆环 + 百分比）。
- 📊 **按窗口细分**：每个 provider 展示自己的窗口（如 5 小时 / 周 / 月）的剩余百分比与重置倒计时；余额类 provider 显示金额而不是进度条。面板按剩余额度从低到高排序。
- ⏱ **启动即刷新，打开即刷新**：应用启动后马上拉取一次，之后每 15 分钟自动刷新，打开面板时若距上次超过 60 秒也会刷新。取数失败时保留上一次的数据并标记为旧数据，同时给出错误文案。
- 🖥 **独立的 JSON CLI**：`aiquota-cli` 输出单行 JSON，包含所有展示中的 provider；单家失败不影响其他家。
- 🔐 **源码不含密钥**：凭据全部在运行时从本机配置文件读取，源码里没有任何硬编码的 key；除了各家自己的接口不发任何数据。
- 🧱 **零依赖**：只用系统框架（SwiftUI、AppKit、Foundation、SQLite3），Command Line Tools 就能编。

## 支持的 provider

- **OpenCode Go**：用 Bearer API key 读取用量接口，展示 5 小时 / 周 / 月三个窗口的剩余百分比。
- **Kimi**：使用 Kimi Code 桌面端登录态（OAuth）或本地配置的 API key，展示各窗口剩余百分比和账号显示名。
- **MiniMax**：Coding Plan 订阅用量接口 + 积分余额接口，展示订阅窗口和积分余额。
- **DeepSeek**：账户余额接口，展示余额金额（不画进度条）。
- **GLM（仅本地用量）**：没有官方剩余额度接口，因此展示从本机 SQLite 聚合的近 7 天 token 用量与最近调用时间，并明确标注为本地用量，不伪装成官方余量。

面板与菜单栏汇总包含 OpenCode Go、Kimi、MiniMax、DeepSeek 四家。GLM 没有官方剩余额度接口，因此不进面板，源码里只保留本地用量估算；OpenDesign 已不再展示（凭据早已过期）。

## 安装

要求：macOS 26 及以上（arm64），Xcode Command Line Tools（`swiftc` 6.4+）。

```bash
git clone https://github.com/Shujun-Chen/AIQuota.git
cd AIQuota
bash build.sh
```

脚本会用 `swiftc` 编译并打包 `AIQuota.app`（ad-hoc 签名），同时编译命令行工具并复制到 `~/.minimax/aiQuota/bin/aiquota-cli`。

可选：用环境变量 `AIQUOTA_SDK` 指定 SDK 路径（默认 `/Library/Developer/CommandLineTools/SDKs/MacOSX26.sdk`）。

## 快速开始

```bash
bash build.sh
open AIQuota.app
```

命令行输出（每行一个 JSON 对象）：

```bash
~/.minimax/aiQuota/bin/aiquota-cli
# {"generatedAt":"2026-12-05T02:40:00Z","providers":[{...}]}
```

## 用法

### 菜单栏应用

启动 `AIQuota.app` 后常驻菜单栏。点击标签打开面板：每个 provider 一行，显示剩余窗口、重置倒计时、余额文本以及错误信息。关闭面板即回到菜单栏。

### 命令行

```bash
aiquota-cli
```

输出一行 JSON：

| 字段 | 含义 |
|---|---|
| `generatedAt` | 快照的 ISO 8601 UTC 时间 |
| `providers[]` | 每个展示中的 provider 一项，顺序固定 |
| `providers[].id` / `name` | provider 标识与显示名 |
| `providers[].remaining` | 剩余百分比（取不到时为 `null`） |
| `providers[].amountText` | 余额类 provider 的金额文本 |
| `providers[].subtitle` / `detailLines` | 人类可读的摘要行 |
| `providers[].error` | 失败原因，成功时为 `null` |
| `providers[].windows[]` | `id`、`label`、`remaining`、`resetsAt`、`resetText`、`displayText` |

某一家失败时仍保留其 `id`/`name`，并在 `error` 中给出原因；其他家不受影响。

## 配置

AIQuota 没有自己的配置文件。它在运行时从本机文件读取凭据（见 `Sources/Credentials.swift`），路径相对于用户主目录：

- **OpenCode Go**：`~/.minimax/config.yaml` 的 `custom_provider.opencode-go.options.apiKey`
- **Kimi**：Kimi Code 桌面端凭证 `~/.kimi-code/credentials/kimi-code.json`；或 `~/.minimax/config.yaml` 中的 `custom_provider.<slug>.options.apiKeys` 列表，可用 `~/.minimax/aiQuota/kimi.json`（`apiKeyId`、`labels`）选择 key 和显示账号名
- **MiniMax**：`~/.minimax/auth/prod/cn/mcode-public/auth.json` 的 `records.*.accessToken`
- **DeepSeek**：`~/.dsh/.credentials.yaml` 中 `deepseek-account-platform/default` 下的 `token`
- **OpenDesign**（不再展示）：`~/.minimax/aiQuota/opendesign.json`
- **GLM 本地用量**：`~/.minimax/v2/sqlite/runtime-state.sqlite` 的 `local_runtime_token_usage` 表

环境变量：

- `AIQUOTA_KIMI_PROVIDER`：指定 `config.yaml` 中 Kimi 的 provider 块名。未设置时会在 `custom_provider` 里自动找 `name` 含 Kimi 的第一个块，找不到则回退 `provider-kimi`。
- `AIQUOTA_SDK`：`build.sh` 使用的 SDK 路径。

这些路径对应某一套本地工具链布局；要接入你自己的账号，把对应凭据文件放到相同位置，或修改 `Credentials.swift` 里的读取路径即可。缺少某个 provider 的凭据只会影响该家。

## 工作原理

- `QuotaStore` 持有各家的快照，负责启动时刷新、每 15 分钟定时刷新，以及打开面板时按需刷新。
- `Providers` 并发的拉取各 provider，并把响应转换成统一的 `Snapshot` / `QuotaWindow` 模型。
- `MenuBarLabel` 按最低剩余额度渲染菜单栏标题；`PanelView` 渲染详情面板（按剩余额度从低到高排列）。
- `Credentials` 只读文件，从不写入或保存密钥。
- `SourcesCLI/main.swift` 是独立入口，复用同一套模型、凭据和 providers，把结果序列化为一行 JSON。

## 项目结构

```text
Sources/              菜单栏 App（SwiftUI）
  App.swift           入口：MenuBarExtra
  MenuBarLabel.swift  菜单栏文字与图标
  PanelView.swift     面板界面
  QuotaStore.swift    状态与 15 分钟刷新定时器
  Providers.swift     各 provider 的取数逻辑
  Credentials.swift   凭据读取（源码不含密钥）
  Models.swift        数据模型
  Formatters.swift    数字 / 时间格式化
SourcesCLI/           独立命令行入口（aiquota-cli）
Info.plist            App 元数据（LSUIElement，无 Dock 图标）
build.sh              编译与打包脚本
```

## FAQ

**需要安装 Xcode 吗？** 不需要。Command Line Tools 就够，`build.sh` 直接调用 `swiftc` 并手工组装 `.app`。
**为什么某一家显示错误？** 它的凭据文件缺失、过期，或该家调整了非公开接口。面板和 CLI 的 `error` 字段会给出原因，其他 provider 照常工作。
**为什么显示的是金额而不是百分比？** MiniMax 积分和 DeepSeek 余额是金额/积分，不是额度窗口，所以用文本展示。
**我的数据会被发到别处吗？** 只会用你自己的凭据发给各家自己的接口；没有统计、服务器或遥测。
**为什么没有 OpenDesign？** 它已不再展示；面板只包含 OpenCode Go、Kimi、MiniMax 和 DeepSeek。

## Roadmap

以下只是想法，不是承诺：

- [ ] 可编辑的凭据路径与设置窗口
- [ ] 某窗口低于阈值时的可选通知
- [ ] 可插拔的 provider 定义
- [ ] Homebrew cask 打包

## 贡献

欢迎提 Issue 和 PR。请保持改动小而可验证：提交前跑 `bash build.sh` 和 `~/.minimax/aiQuota/bin/aiquota-cli`，不要提交真实的 key 或 token，并保持 CLI 的 JSON 结构向后兼容。贡献按 MIT 许可授权。

## 许可

[MIT](LICENSE) © 2026 heyMerlin。与各 provider 无关联；所有产品名与商标归各自持有人所有。

## 致谢

- Apple [SwiftUI](https://developer.apple.com/documentation/swiftui)、[AppKit](https://developer.apple.com/documentation/appkit) 与 [MenuBarExtra](https://developer.apple.com/documentation/swiftui/menubarextra)。
- 被查询用量接口的各家服务——OpenCode、Kimi、MiniMax、DeepSeek、OpenDesign。
