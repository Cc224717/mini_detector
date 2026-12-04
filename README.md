# mini_detector（Rust）

统一检测引擎 + 按工具的薄适配器。  
**当前闭环：只认真做 bindgen 的 TRE（崩溃）+ MEM（布局），盲测后再对标签。**

## 怎么跑（推荐）

```powershell
cd mini_detector

# bindgen 盲测闭环：检测时不看 Cause，跑完再算召回/精确率
cargo run -- eval-bindgen

# 只看几个用例
cargo run -- eval-bindgen --ids 5,12,8

# 有 bash + bindgen CLI 时再试 live
cargo run -- eval-bindgen --live
```

通用扫描：

```powershell
cargo run -- scan --tool bindgen --blind --checkers tre,layout
cargo run -- list-checkers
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
