# cc-clash × ClashX 对齐计划（UI + 功能）

> 目标：把 cc-clash 从「Rust 内核已就绪、UI 是空壳」推进到一个对标 ClashX / ClashX Pro
> 的、可日常使用的桌面代理客户端。本计划以 ClashX 的信息架构与功能集为参照，逐屏、逐能力落地。

---

## 0. 现状盘点（Gap 分析）

**内核侧（Rust）已具备：**
- 真实数据面：SOCKS5/HTTP mixed inbound → 路由 → 出站 → 双向转发（有 e2e 测试）
- 真实协议出站：Shadowsocks(AEAD)、Trojan(TLS)、VLESS(TLS/TCP)
- 订阅解析：Clash YAML + Base64/SIP002 + trojan:// URI
- 控制平面：Clash External Controller 兼容 REST（cc-controller），yacd/metacubexd 可连
- Rule/Global/Direct 三模式、实时连接表 + kill、URL 延迟测速原语
- CoreApi 已扩展为 Clash 形状（proxies/connections/delay/mode/rules/version）

**UI 侧（Flutter）严重滞后 —— 这是「差很多」的根因：**
- 只有 1 个 stub 屏 `dashboard_screen.dart`：Load demo / Start / Stop / Diagnosis 四个按钮
- FFI (`cc-ffi`) **尚未导出** proxies/connections/delay/mode/rules/version → Dart 拿不到这些数据
- AppState 只有 runtime/log/diagnosis，**没有** 节点、组、连接、流量、规则、订阅、设置
- 无菜单栏（macOS 核心交互形态）、无系统代理开关、无流量图表、无节点选择/测速 UI
- 未接真实 bridge（仍是 MockCcBridge）

**结论：** 补齐的重点不是内核，而是「FFI 导出 → 状态模型 → 各功能屏 → macOS 菜单栏 → 系统集成」这条 UI 链路。

---

## 1. ClashX 参照的信息架构

ClashX 的能力分布在两个层面：

**A. 菜单栏（Menu Bar，macOS 主入口）**
- 实时上/下行速率显示（菜单栏图标旁）
- 出站模式切换：规则 / 全局 / 直连（Rule/Global/Direct）
- 「设置为系统代理」开关
- 「增强模式」(TUN) 开关
- 代理组 → 节点 二级菜单，直接选节点
- 配置（订阅）子菜单：切换/更新
- 启动/退出、检查更新、打开仪表盘

**B. 仪表盘窗口（Dashboard，对标 Yacd/metacubexd）**
- 概览：上/下行速率曲线、连接数、内存
- 代理(Proxies)：分组卡片、节点列表、延迟色块、一键测速、点选切换
- 配置(Config)：订阅列表、导入/更新/删除、拖拽 YAML
- 连接(Connections)：实时连接表、源/目标/规则/链路/速率、单条 kill、全部 kill
- 规则(Rules)：规则列表 + 命中统计
- 日志(Logs)：实时日志流、级别过滤
- 设置(Settings)：端口、allow-lan、DNS、开机自启、主题

---

## 2. 分阶段任务计划

### 阶段 A：打通 FFI → UI 数据链路（基础，阻塞后续所有 UI）
- **A1** cc-ffi 导出 Clash 控制面：`cc_proxies` / `cc_connections` / `cc_test_delay` /
  `cc_get_mode` / `cc_set_mode` / `cc_rules` / `cc_version` / `cc_close_connection` /
  `cc_close_all_connections`（JSON 字符串跨界，镜像 CoreApi）
- **A2** Dart 侧 `CcBridge` 接口扩展同上方法；`MockCcBridge` 提供逼真假数据（多组多节点、
  流动的连接、随机延迟），保证无内核也能开发 UI
- **A3** 领域模型 Dart 化：`ProxyInfo/ProxyGroup`、`Connection/ConnectionSnapshot`、
  `RuleInfo`、`OutboundMode`、`TrafficStat`（与 cc-contracts::control 对齐）
- **A4** AppState 扩展：`proxies`、`groups`、`connections`、`traffic(up/down/history)`、
  `rules`、`mode`、`subscriptions`、`settings`；AppController 增加对应 intent 方法与轮询/流合并

### 阶段 B：仪表盘核心屏（对标 Yacd）
- **B1** 应用骨架：左侧导航（概览/代理/配置/连接/规则/日志/设置）+ 内容区，Material3 + 深色模式
- **B2** 概览屏：实时上/下行速率双曲线图（自绘 CustomPainter，60s 滑窗）、连接数、内存、当前模式
- **B3** 代理屏：按组渲染卡片；组内节点网格；延迟色块（绿/黄/红）；点选切换（调 select）；
  「测速本组」批量 test_delay；url-test 组显示自动选中项
- **B4** 连接屏：实时表格（源IP/host/规则/链路chains/上下行/时长）；单条 kill、全部 kill；
  按 host/规则过滤
- **B5** 规则屏：规则列表（类型/内容/目标），搜索过滤
- **B6** 日志屏：实时日志流 + 级别过滤（源自 EventBus log 事件）
- **B7** 设置屏：mixed 端口、allow-lan、日志级别、主题切换、测速 URL

### 阶段 C：订阅 / 配置管理
- **C1** 订阅数据：cc-ffi 导出订阅导入/更新（拉取 URL → cc-subscription 解析 → load_profile）；
  订阅元数据（名称/URL/更新时间/流量用量若有）
- **C2** 配置屏：订阅列表卡片、添加(URL)、更新、删除、设为当前；拖拽 YAML 文件导入
- **C3** 导入前校验：解析失败精确报错（复用 cc-subscription 错误码）

### 阶段 D：macOS 菜单栏与系统集成（ClashX 的灵魂）
- **D1** 菜单栏驻留：`tray_manager` + `system_tray`，图标 + 实时速率文本渲染
- **D2** 菜单项：模式切换、系统代理开关、代理组→节点二级菜单、订阅切换/更新、打开仪表盘、退出
- **D3** 系统代理设置：macOS `networksetup` / SCDynamicStore 写入（platform-macos crate 落地真实实现）
- **D4** 开机自启：`LaunchAtLogin`；窗口关闭最小化到菜单栏而非退出
- **D5**（可选/后续）增强模式 TUN 开关占位 → 接入 platform TUN 能力

### 阶段 E：接真实内核 + 打磨
- **E1** flutter_rust_bridge codegen 跑通，`RealCcBridge` 替换 Mock，main.dart 切换
- **E2** 端到端联调：真实订阅 → 启动 → 系统代理 → 浏览器走代理 → 连接表/流量图有数据
- **E3** 内核补强（并行，非 UI 阻塞）：WebSocket 流(/traffic /logs /connections)、
  url-test/fallback 自动选路、VMess、Hysteria2/TUIC

---

## 3. 建议执行顺序

A（数据链路）→ B（仪表盘，最直观地消除「空壳感」）→ C（订阅）→ D（菜单栏/系统代理，macOS 体验）→ E（真机联调）。

内核补强项（WS 流、url-test、VMess、Hy2/TUIC）可与 UI 并行推进，不阻塞主线。

---

## 4. 完成定义（Definition of Done）

对齐 ClashX 的「可日常用」门槛：
1. 菜单栏常驻，显示实时速率，可切模式、开关系统代理、选节点
2. 仪表盘六屏可用：概览曲线、代理测速切换、实时连接+kill、规则、日志、设置
3. 订阅可导入/更新/切换，拖拽 YAML 可用
4. 接真实内核，浏览器经系统代理走 cc-clash，流量/连接/延迟数据真实
