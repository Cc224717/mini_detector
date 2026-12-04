# mini_detector — 互操作工具 Bug 检测骨架（Rust）

面向 IT1（bindgen / cbindgen / cxx）的**可演进检测框架**。  
大方向见 [ARCHITECTURE.md](./ARCHITECTURE.md)。

**默认 offline**：不装 bindgen 也能跑，只分析用例目录里已有产物 + 对照标签。

## 快速开始

```powershell
cd mini_detector
cargo run -- --tool bindgen --ids 5,8,12,9 --out out/demo_report.json
cargo run -- --list-checkers
```

发布二进制后：

```powershell
cargo build --release
.\target\release\mini_detector.exe --tool bindgen --ids 5,12
```

## 目录

```text
src/
  main.rs           # clap CLI
  models.rs         # Case / Finding / Report
  discover.rs       # 扫描 IT1/testcases
  labels.rs         # labelling CSV
  config.rs         # config.json
  pipeline.rs       # 编排
  eval.rs           # 相对标签的粗召回
  live.rs           # --live 跑 reproduce.sh
  checkers/
    mod.rs          # trait Checker + 注册表
    tre.rs / layout.rs / compile_fail.rs / output_diff.rs
    idre.rs / ufc_signature.rs / incomplete.rs   # stubs
```

## Checker

| 名称 | 默认 | 说明 |
|------|------|------|
| `tre` | on | panic / segfault → TRE |
| `compile` | on | 编译失败日志 |
| `layout` | on | size/align/offset → MEM |
| `diff` | on | generated vs reported |
| `idre` / `ufc_signature` / `incomplete` | off | Phase-5 stubs |

可用 `config.json` 或 `--checkers tre,layout` 控制。

## 学习顺序

见 [LEARNING.md](./LEARNING.md)。
