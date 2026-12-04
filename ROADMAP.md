# ROADMAP

按这条线推进即可，不必等「学完」再动手——骨架已经能跑。

## P0 — Offline 金标准扫描 ✅

- [x] 发现 IT1 用例
- [x] 挂上 labelling CSV
- [x] TRE / MEM / compile / diff 四个 checker
- [x] JSON + CSV 报告

## P1 — 可演进骨架 ✅（本次）

- [x] `ARCHITECTURE.md` 定大方向
- [x] `config.json` + checker 注册表
- [x] `--checkers` / `--min-severity` / eval 粗召回
- [x] IDRE / UFC / INC 预留 stub

## P2 — Live 复现

- [ ] Windows / Git Bash 下稳定跑 `reproduce.sh`
- [ ] 把 live stdout/stderr 写成临时 `error_message.live.txt` 再喂给 checker
- [ ] 超时、缺 CLI、缺依赖时的清晰 notes

## P3 — 真编译预言机

- [ ] 对 `generated_bindings.rs` 调 `rustc --crate-type lib` / `cargo check`
- [ ] 区分「工具 panic」与「生成物编不过」
- [ ] 把 compile checker 从「读日志」升级为「可选真编译」

## P4 — ABI / Layout 实测

- [ ] 为 MEM 用例生成最小 harness，比对 C 与 Rust `size_of`/`align_of`/`offset_of`
- [ ] 参考 bindgen 自带 layout tests

## P5 — Taxonomy 子类加深

- [ ] 实现 `checkers/idre.rs`（非法标识符、重复定义；可用 `syn`）
- [ ] 实现 `checkers/ufc_signature.rs`（签名 / mut / link_name）
- [ ] 实现 `checkers/incomplete.rs`（缺类型 / 缺 repr）
- [ ] 每个子类用 IT1 对应标签做回归

## P6 — 生成与缩小

- [ ] 接入 csmith（或自研 header 生成）找新崩溃
- [ ] 失败用例自动缩小（C-Reduce / 自写 delta）
- [ ] 新发现入库格式与 IT1 对齐

## 建议你个人的推进节奏

1. 先只开 tre/layout：`cargo run -- --checkers tre,layout --tool bindgen --ids 5,12`
2. 看 eval 里 TRE/MEM 召回，改规则再跑
3. 选一个 stub（建议 `idre`）按 LEARNING.md 填空实现
4. 有工具链后再碰 P2/P3
