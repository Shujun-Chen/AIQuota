# DSH 用量圆环（Windows 桌面挂件）

常驻 Windows 桌面左下角的 AI 订阅用量徽章：38px 圆形仪表盘弧 + 悬停深色详情卡片，用来快速查看各订阅窗口的已用百分比、重置时间、余额与今日 Token 消耗。

> 与仓库根目录的 macOS 菜单栏版 AIQuota 互补；本目录是独立的 Windows Rust 实现，不参与根目录的 macOS 构建。

## 功能概览

- **本体徽章**：每个带 5 小时窗口的订阅画一枚 38px 开口圆环（外弧 = 5h 已用百分比），内部上中下三层分别是窗口重置倒计时、月/周剩余百分比和官方单色品牌图标；内底完全透明。
- **悬停卡片**：只在最左侧徽章圆环热区触发；深色渐变玻璃卡片展示今日 Token 总量、按订阅分组的窗口彩条与倒计时、积分/余额、以及按调用端分组的 Token 明细。
- **监控对象**：Kimi、MiniMax、OpenCode、OpenDesign、DeepSeek；配置里支持 `hidden: true` 临时隐藏订阅而不删除配置段。
- **凭据安全**：`apiKey`、`accessToken`、`refreshToken`、`cookie`、`controlKey` 等敏感字段使用 Windows DPAPI 加密（`dpapi:v1:` 前缀），源码中不包含任何密钥。

## 构建

要求 Windows 10/11、Rust 工具链（stable MSVC）。

```powershell
cargo build --release
# 产物：target/release/dsh-usage-widget.exe
```

测试：

```powershell
cargo test --release
```

## 运行与配置

- 默认读取可执行文件同目录下的 `config.json`，可用环境变量 `DSH_CONFIG_PATH` 指定其他路径。
- `config.json` 包含 `subscriptions` 列表与各提供商配置段（`kimi` / `minimax` / `opencode` / `deepseek` / `opendesign`）。敏感字段首次以明文读入后会自动加密写回；不要把 `config.json` 提交到仓库。
- 调试/验证开关（不创建窗口、不移动鼠标，适合离屏检查界面）：
  - `--dump-tip <out.bmp>`：导出完整的悬停详情卡片及同名 `.json` 模型；
  - `--dump-body <out.bmp>`：导出本体徽章条；
  - `--mem-check`：分阶段输出内存占用日志后退出。

## 数据来源

各订阅用量来自其官方接口（Kimi Code、MiniMax、OpenCode Go、OpenDesign、DeepSeek 余额）；今日 Token 统计读取本机 MCode 的 SQLite 账本与 Kimi Code 的会话日志（`~/.kimi-code/sessions/**/wire.jsonl`），只读访问，不上传任何本地数据。
