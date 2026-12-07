# mini_detector（Rust）

统一检测引擎 + 按工具的薄适配器。  
**当前闭环：IT1 细类（47 个 sub-cause）离线盲测；bindgen 为主，cbindgen/cxx 可一并扫本地目录。**

## 怎么跑（推荐）

```powershell
cd mini_detector

# 大类：TRE + MEM（bindgen）
cargo run --release -- eval-bindgen

# 小类：仅 bindgen（本地 198 目录）
cargo run --release -- eval-bindgen-sub --out out/bindgen_sub_batch14.json

# 尽可能全测：本地全部 testcase（bindgen+cbindgen+cxx，约 257 目录）
cargo run --release -- eval-it1-sub --out out/it1_sub_all.json

# 抽查
cargo run --release -- eval-bindgen-sub --ids 5,12,13,4

# 有 bash + bindgen CLI 时再试 live
cargo run --release -- eval-bindgen --live
```

通用扫描：

```powershell
cargo run --release -- scan --tool cbindgen --checkers extra,tre,misc
cargo run --release -- list-checkers
```

## 架构

```text
CLI (scan | eval-bindgen)
   → pipeline（blind：先检测后贴标签）
   → tools/{bindgen,cbindgen,cxx} 适配器
   → checkers/{tre,layout,...}
   → BlindTreMemEval 指标
```

- **一个整体框架**，不是三个独立工具  
- cbindgen / cxx 适配器目前是 stub  
- IT1 可复现子集 = 测试集，不需要抓全网  

## 评测协议

1. 检测阶段不读 Cause 标签（blind）  
2. 只用 `tre` + `layout` 强信号  
3. 事后对比 CSV 标签，报告 TRE/MEM 召回与精确率  

详见 `ARCHITECTURE.md` / `ROADMAP.md` / `LEARNING.md`。
