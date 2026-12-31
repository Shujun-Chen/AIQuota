# DSH 用量圆环（Windows 桌面挂件）

常驻 Windows 桌面左下角的 AI 订阅用量徽章：38px 圆形仪表盘弧 + 悬停深色详情卡片，用来快速查看各订阅窗口的已用百分比、重置时间、余额与今日 Token 消耗。

> 与仓库根目录的 macOS 菜单栏版 AIQuota 互补；本目录是独立的 Windows Rust 实现，不参与根目录的 macOS 构建。

## 功能概览

- **本体徽章**：每个带 5 小时窗口的订阅画一枚 38px 开口圆环（外弧 = 5h 已用百分比），内部上中下三层分别是窗口重置倒计时、月/周已用百分比和官方单色品牌图标；内底完全透明。
- **悬停卡片**：只在最左侧徽章圆环热区触发；深色渐变玻璃卡片展示今日 Token 总量、按订阅分组的窗口彩条与倒计时、积分/余额、以及按调用端分组的 Token 明细。额度卡网格的列数随订阅数量自适应（1→1 列、2→2 列、3→3 列、4+→2 列），卡片宽度跟着列数一起变；纯余额订阅不占大胶囊，余额/积分并进标题区、与「今日用量」大数字同一行右对齐（放不下才回退到底部紧凑条）；正文按词换行，拉丁单词不会被劈开。
- **监控对象**：Kimi、MiniMax、OpenCode、OpenDesign、DeepSeek 余额、WorkBuddy 积分；配置里支持 `hidden: true` 临时隐藏订阅而不删除配置段。
- **次序可自定**：圆环条与弹窗共用同一份显示次序，默认按标题首字母，可用 `order` 配置项或命令行子命令调整。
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
- `config.json` 包含 `subscriptions` 列表与各提供商配置段（`kimi` / `minimax` / `opencode` / `deepseek` / `opendesign` / `workbuddy`）。敏感字段首次以明文读入后会自动加密写回；不要把 `config.json` 提交到仓库。
- 调试/验证开关（不创建窗口、不移动鼠标，适合离屏检查界面）：
  - `--dump-tip <out.bmp>`：导出完整的悬停详情卡片及同名 `.json` 模型；
  - `--dump-body <out.bmp>`：导出本体徽章条；
  - `--mem-check`：分阶段输出内存占用日志后退出。

## 调整显示次序与暂停/恢复订阅

这几个子命令**只读写 `config.json`**：不创建窗口、不取数、不移动鼠标，所以挂件的点击穿透
（`WS_EX_TRANSPARENT`）与悬停命中判定完全不受影响。

```powershell
$widget = '...tools\dsh-usage-widget\dsh-usage-widget.exe'

& $widget --list-order                        # 看当前显示次序（圆环条与弹窗一致）
& $widget --set-order opendesign-go,kimi       # 指定次序（写 id 或 kind 都行）
& $widget --set-order default                  # 恢复默认次序（按标题首字母）
& $widget --hide opencode-go                  # 暂停监控某个订阅
& $widget --show opencode-go                  # 恢复监控
```

- **次序共用**：`order_subscriptions_with()` 在取数完成后排一次序，渲染层照着画，
  所以本体上的环顺序与悬停卡片里的块顺序永远一致。默认次序是「纯余额订阅压到最右，
  其余按标题逐位首字母升序」；配了 `order` 就以 `order` 为准，没列出的按默认规则排在后面。
- **`--hide` 可逆**：只在该订阅项上写 `hidden: true`，配置段与凭据原样保留，
  随时 `--show` 恢复。`hidden` 的订阅不取数、不显示、不占环位。
- 用 PowerShell 的调用运算符 `&` 运行才有控制台输出（`Start-Process` 看不到，但同样会写进
  `widget-rust.log`）；程序自己读—改—写，凭据始终以 DPAPI 密文落盘，不用手改 JSON。
- 写入是原子的（临时文件 + rename）；配置读不出来时直接报错，不会用空配置覆盖原文件。
- 每轮取数都会重新读 `config.json`，改完下一轮（约 60 秒内）生效，不用重启。

等价的 JSON 写法：

```json
{
  "order": ["opendesign-go", "kimi"],
  "subscriptions": [
    { "id": "opencode-go", "title": "OpenCode", "kind": "opencode", "hidden": true }
  ]
}
```

## 数据来源

各订阅用量来自其官方接口（Kimi Code、MiniMax、OpenCode Go、OpenDesign、DeepSeek 余额、WorkBuddy 积分）；今日 Token 统计读取本机 harness（mavis）的 SQLite 账本（桌面端 dataDir 与 CLI 的数据目录两份账本跨库去重后累加，合成一个总数，不标来源；CLI 目录取自用户级环境变量 `MAVIS_DATA_DIR` / `MINIMAX_DATA_DIR`）与 Kimi Code 的会话日志（`~/.kimi-code/sessions/**/wire.jsonl`），只读访问，不上传任何本地数据。