# ROADMAP

## 当前闭环（已做）

- [x] 统一引擎 + `tools/` 适配层（bindgen 实装，cbindgen/cxx stub）
- [x] `eval-bindgen`：blind TRE+MEM，事后对比标签
- [x] 检测不读 Cause；live 日志优先于 offline 日志
- [x] 去掉依赖标签的 MEM 软信号
- [x] 小类 batch1：Panic, SIGSEGV, Size/Align/Offset, Invalid Identifier, Duplicate Definition
- [x] 小类 batch2：Missing Type/Function, Alias Cycle, Name Shadowing, Packed+Align conflict, Missing/Wrong Derived Trait
- [x] 小类 batch3：UFC 签名/类型/可变性/link_name/常量；Missing Generic/Wrapper/Attribute/Constant；TBE 配置启发式
- [x] 小类 batch4：CPI Platform/Version/Target；Incorrect Comment；Unsafe FFI；Unexpected Warning；Overflow；Unused Type Parameter；Incorrect Import Path；Infinite Loop/Slow；Missing Alias；Incorrect Data Type 成对类型加强

## 小类下一批（更难 / 样本杂）

- [x] 加强 CPI Version/Target（clang expected、`-target`）
- [x] 加强 TBE Misbehaving Config（blocklist 泄漏、derive/shape）
- [x] Comment 日志 / Unexpected Warning(RUST_LOG) / 递归模板 Infinite Loop
- [x] batch5：TBE Config 加强（derive/size_t/must_use/overlap）；DTE 成对 derive；Unsafe `__BindgenUnionField`；wasm-ld signature
- [x] batch6：指针 mutability；fn-pointer alias/sole-fn signature；opaque DataType；generic `T`；with-derive 缺失；i686 stdcall LinkName
- [x] batch7：Wrong Derived（E0277 Hash/Eq + no-copy）；thread_local/packed Attribute；ull→i64 DataType；#define Constant；old rust-target Slow；bitfield Version
- [x] batch8：Missing Lifetime Bound；Config 全覆盖；Infinite Loop(cxx crash)；Wrong Derived 1.0；LinkName 收紧；rustified bitfield DataType
- [ ] Incorrect Namespace / Declaration Order（bindgen 标签集中几乎无样本）
- [ ] Missing Function / Alias 无 reported 仍弱；部分启发式 precision 仍一般


## 下一步工程

- [ ] 本机安装 bindgen 后用 `--live` 重跑
- [ ] 可选 `rustc` 真编译生成物
- [ ] cbindgen / cxx 适配器

## 先不要做

- 一次做完 50 个小类  
- 全网抓 crates 分析业务 FFI
