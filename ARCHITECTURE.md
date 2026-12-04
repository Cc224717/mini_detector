# 大方向：Interop Bug Detector

## 一句话目标

**用可插拔 checker 自动发现 C/C++↔Rust 互操作工具（bindgen / cbindgen / cxx）的缺陷，并以 IT1 已标注复现用例作为回归金标准。**

本工具检测的是「绑定生成器 / 互操作工具是否出错」，不是一般业务代码 lint。

---

## 核心思路（为什么这样建）

互操作工具没有单一「正确输出」规格时，工业界常用组合拳：

1. **强信号优先**：崩溃（TRE）、布局错（MEM）、编译失败 —— 假阳性低  
2. **弱预言机辅助**：差分（generated vs reported / 多版本互比）  
3. **静态规则渐进**：按 taxonomy 子类加 checker（IDRE、UFC 签名……）  
4. **标签回归**：IT1 CSV 当 ground truth，持续算检出率 / 误报率  

学的是 Clang Analyzer / Rudra 的「小 checker + 统一引擎」，以及编译器测试的「差分 + 缩小用例」。

---

## 分层架构

```text
┌─────────────────────────────────────────────────────────┐
│  CLI (src/main.rs, clap)                                 │
│  参数：工具/用例过滤、checker 开关、offline|live、报告路径   │
└───────────────────────────┬─────────────────────────────┘
                            │
┌───────────────────────────▼─────────────────────────────┐
│  Pipeline                                                │
│  discover → attach labels → [optional live] → checkers   │
│           → aggregate findings → evaluate vs labels      │
└───────┬─────────────────────┬───────────────────────────┘
        │                     │
┌───────▼────────┐   ┌────────▼────────┐
│  Corpus        │   │  Checker Registry│
│  IT1 folders   │   │  name → plugin   │
│  + label CSV   │   │  enable/disable  │
└────────────────┘   └────────┬────────┘
                              │
              ┌───────────────┼───────────────┐
              ▼               ▼               ▼
         Phase-1         Phase-2          Phase-3
         TRE/MEM/        Live 真跑         语义/差分加深
         compile/diff    rustc/cargo       ABI 实测、AST
```

---

## 数据契约（尽量少改）

| 类型 | 职责 |
|------|------|
| `Case` | 一个复现目录 + 可选标签 |
| `Finding` | 单个 checker 的一次命中（signal / severity / evidence） |
| `CaseResult` | 一案全部 findings + 与标签的粗匹配 |
| `Report` | 整次运行的汇总 + 可选 eval 指标 |

**约定**：checker 只产出 `Finding`，不写报告、不读配置副作用；pipeline 负责编排。

---

## Phase 规划（骨架已为后续留口）

| Phase | 内容 | 状态 |
|-------|------|------|
| **P0** | Offline 扫 IT1：TRE / MEM / compile / diff | ✅ 已有 |
| **P1** | 配置、注册表、eval、预留 taxonomy checker 槽位 | ✅ 本次加固 |
| **P2** | Live：执行 `reproduce.sh`，捕获 exit/stdout 再跑 checker | 🔌 接口已有 |
| **P3** | 真编译：`rustc`/`cargo check` 生成物 | 📝 预留 |
| **P4** | ABI 实测：`size_of`/`offset_of` harness | 📝 预留 |
| **P5** | 按子类加深：Invalid Identifier、Missing Type、签名差分… | 📝 stub |
| **P6** | 模糊测试入口：对接 csmith 类生成器 | 📝 预留 |

---

## 成功标准（用来判断「骨架有没有用」）

短期：

- 不装 bindgen 也能 offline 跑完全部 IT1  
- `MEM` / `TRE` 标签用例上，高置信 signal 有可解释命中  
- 新增一个 checker = 一个文件 + 注册一行  

中期：

- eval 报告里能看到按 `cause_high` 的检出覆盖  
- live 模式在装好工具链的机器上可复现部分用例  

长期：

- 能在「未标注新 issue / 随机 header」上给出可分级告警  
- 假阳性可控（severity + precision_filter）

---

## 刻意不做的事（避免骨架臃肿）

- 不做完整符号执行 / 抽象解释引擎（可后接 FFIChecker 思路）  
- 不做 GUI  
- 不把「标签分类器」和「缺陷检测器」混成一个模型；标签只用于评估与对照  
