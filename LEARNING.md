# 怎么读这个 Rust 骨架

配合 [ARCHITECTURE.md](./ARCHITECTURE.md) 一起看。

## 数据流

```text
IT1/testcases/<tool>/<id>/
        │
        ▼
  discover.rs  ──► Case
        │
        ▼
  labels.rs    ──► 挂上 Cause / Symptom
        │
        ▼
  checkers::*  ──► Finding（trait Checker）
        │
        ▼
  pipeline.rs  ──► CaseResult + eval
        │
        ▼
  main.rs      ──► 终端 + JSON/CSV
```

## 关键类型对应

| 概念 | 位置 |
|------|------|
| 插件接口 | `checkers::Checker` trait |
| 注册表 | `checkers::build_checkers` |
| 数据结构 | `models.rs` + `serde` |
| CLI | `clap` in `main.rs` |

## 第一个小实验

打开 `src/checkers/tre.rs`，给包含 `Not an item` 的 panic 单独一个 `signal`，然后：

```powershell
cargo run -- --tool bindgen --ids 5
```

## 下一步（Rust 更合适的方向）

1. `Command` 调 `rustc` / `cargo check` 真编译生成物  
2. 直接依赖 `bindgen` crate，或 shell 出 CLI 做 live 生成  
3. 用 `syn` 解析生成的 `.rs` 做 IDRE  
4. 写 harness 实测 `size_of` / `offset_of`（MEM）
