# AIQuota

macOS 菜单栏里的 AI 订阅额度监控工具：常驻菜单栏，显示各家剩余额度/余额，点开面板看每个窗口的余量与重置倒计时。附带一个独立的命令行工具 `aiquota-cli`，输出单行 JSON，便于脚本或其他面板调用。

纯 Swift 编写（SwiftUI + AppKit），无第三方依赖；用系统自带的 `swiftc` 直接编译打包，不需要 Xcode 工程。

## 监控的 provider

- OpenCode Go：opencode.ai 用量接口（Bearer key），展示 5 小时 / 周 / 月三个窗口的剩余百分比
- Kimi：Kimi Code 桌面端登录态（OAuth）或本地配置的 API key，展示各窗口剩余百分比，也用于账号显示名
- MiniMax：Coding Plan 订阅用量 + 积分余额接口，展示订阅窗口剩余百分比与积分余额
- DeepSeek：账户余额接口，展示余额金额（不画进度条）
- GLM（本地用量）：本机 SQLite 里的 token 用量记录，展示近 7 天累计 token 与最近调用时间（非官方余量）

面板默认展示 OpenCode Go、Kimi、MiniMax、DeepSeek；GLM 只因没有官方余量接口而以「本地用量」形式存在，OpenDesign 已停止支持。

## 构建

要求 macOS 26+、Xcode Command Line Tools（`swiftc` 6.4+）。

```bash
bash build.sh
```

脚本会用 `swiftc` 编译并打包 `AIQuota.app`（ad-hoc 签名），同时编译命令行版 `aiquota-cli` 并复制到 `~/.minimax/aiQuota/bin/aiquota-cli`。

可选环境变量：`AIQUOTA_SDK` 指定 SDK 路径（默认 `/Library/Developer/CommandLineTools/SDKs/MacOSX26.sdk`）。

运行：

```bash
open AIQuota.app
```

## 命令行输出

```bash
~/.minimax/aiQuota/bin/aiquota-cli
# {"generatedAt":"2026-12-05T02:40:00Z","providers":[{...}]}
```

每行一个 JSON 对象：`generatedAt` 加 `providers` 数组；单家失败不影响其他家，失败项保留 `id`/`name` 并在 `error` 里给出原因。

## 凭据配置

源码中不保存任何密钥或令牌，全部在运行时从本机文件读取（`Sources/Credentials.swift`）：

- **OpenCode Go**：`~/.minimax/config.yaml` 的 `custom_provider.opencode-go.options.apiKey`
- **Kimi**：Kimi Code 桌面端凭证 `~/.kimi-code/credentials/kimi-code.json`；或 `~/.minimax/config.yaml` 中 `custom_provider.<provider-slug>.options.apiKeys` 列表（可选 `~/.minimax/aiQuota/kimi.json` 指定 `apiKeyId` 与账号标签）
- **MiniMax**：`~/.minimax/auth/prod/cn/mcode-public/auth.json` 里的 `accessToken`
- **DeepSeek**：`~/.dsh/.credentials.yaml` 里 `deepseek-account-platform/default` 的 `token`
- **OpenDesign**：`~/.minimax/aiQuota/opendesign.json`
- **GLM 本地用量**：`~/.minimax/v2/sqlite/runtime-state.sqlite` 的 `local_runtime_token_usage` 表

这些路径是作者本机工具链的约定。若要接入你自己的账号，把对应的配置文件（或用你本机的工具链凭证）放到相同位置即可；也可以直接修改 `Credentials.swift` 里的读取路径。Kimi 的 provider slug 会自动从 `~/.minimax/config.yaml` 的 `custom_provider` 里找名字含 Kimi 的那个块；也可用环境变量 `AIQUOTA_KIMI_PROVIDER` 显式指定。

没有某个 provider 的凭据时，对应项显示为缺失或失败，不影响其他 provider。

## 目录结构

```
Sources/            菜单栏 App（SwiftUI）
  App.swift         入口：MenuBarExtra
  MenuBarLabel.swift 菜单栏文字与图标
  PanelView.swift   面板界面
  QuotaStore.swift  状态与 15 分钟定时刷新
  Providers.swift   各 provider 的取数逻辑
  Credentials.swift 凭据读取（只读文件，不含密钥）
  Models.swift      数据模型
  Formatters.swift  数字/时间格式化
SourcesCLI/         独立命令行入口（aiquota-cli）
Info.plist          App 元数据（LSUIElement，无 Dock 图标）
build.sh            编译与打包脚本
```

## 说明与限制

- 各家接口均为非正式公开接口，字段或路径可能随官方调整而变化；取数失败时界面会给出错误文案。
- MiniMax 积分/余额、DeepSeek 余额是金额或积分，不是百分比。
- 每 15 分钟自动刷新一次；应用启动后立即拉取一次。
- 本项目与各 provider 无关联。

## 许可

MIT
