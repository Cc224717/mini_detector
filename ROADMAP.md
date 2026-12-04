# ROADMAP

## 当前闭环（已做）

- [x] 统一引擎 + `tools/` 适配层（bindgen 实装，cbindgen/cxx stub）
- [x] `eval-bindgen`：blind TRE+MEM，事后对比标签
- [x] 检测不读 Cause；live 日志优先于 offline 日志
- [x] 去掉依赖标签的 MEM 软信号

## 下一步

- [ ] 本机安装 bindgen 后用 `--live` 重跑，对比 offline 差异
- [ ] 对 generated_bindings.rs 做可选 `rustc` 真编译（仍先 bindgen）
- [ ] cbindgen 适配器：复用同一套 tre（工具崩溃）流水线
- [ ] cxx 适配器

## 先不要做

- 全网抓 crates 分析业务 FFI  
- 同时开三条工具线做语义 UFC 细类
