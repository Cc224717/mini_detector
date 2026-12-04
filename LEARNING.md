# 怎么读

## 先跑

```powershell
cargo run -- eval-bindgen --ids 5,12
```

看终端里的 TRE/MEM recall/precision。

## 再读代码

1. `src/tools/bindgen.rs` — 工具适配器  
2. `src/pipeline.rs` — blind：检测前清标签，检测后再恢复用于打分  
3. `src/checkers/tre.rs` / `layout.rs` — 两个强 checker  
4. `src/eval.rs` → `evaluate_blind_tre_mem` — 事后指标  

## 改规则实验

改 `tre.rs` 后：

```powershell
cargo run -- eval-bindgen
```

只看 TRE 的 recall/precision 有没有变好。
