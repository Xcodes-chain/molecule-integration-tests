# Wire 规范、跨语言互操作、`no_std` 与下游 CKB Schema 契约用例

## 导读

- **这个模块要验证什么**：验证 Molecule 所有基础与复合类型的规范二进制编码（固定数组、结构体、定长/变长向量、表、可选值、自定义 ID 联合体），确认 Rust 标准库、Rust `no_std + bytes_vec`、C11 头文件（含整数辅助宏）三套实现对同一套二进制线格式的读写与校验完全一致，并验证真实 CKB 生产 schema（`blockchain.mol` + `extensions.mol`）在代码生成与 C/Rust 编译下不发生漂移。
- **行为变化**：基线覆盖 `nervosnetwork/molecule` `master`（含 `#118`、`#120`）；新增 C 端 `molecule_integer.inc` 独立实测、`no_std + bytes_vec` 特性矩阵独立编译验证及真实 CKB 下游 schema 回归。
- **最怕出什么问题**：字节序/符号位错位、兼容模式放过畸形尾偏移、`no_std + bytes_vec` 与 `std` 产生不同线格式、Rust 与 C 互编不兼容、或上游改动悄悄破坏 CKB 生产 schema 编译。
- **能测到什么**：通过生成真实 Rust/C 绑定、`gcc -std=c11` 编译运行 C 程序、构建真实 `no_std + alloc + bytes_vec` 子工程并与手写 wire 字面量逐字节核对完成黑盒集成验证。
- **测不到的**：物理大端主机与 32 位 `usize` 宿主字长截断语义（当前宿主为 64 位小端 `x86_64`，由跨平台 CI 与上游单测覆盖）。

依据：`nervosnetwork/molecule` `docs/encoding_spec.md`、`bindings/rust/src/`、`bindings/c/include/`、`schemas/ckb_sample.mol`、`schemas/downstream/{blockchain,extensions}.mol`。

## 需要你决定

- 无

## 用例

<!-- TEST-CASES-BEGIN -->
| 用例 | 场景 | 预期结果 | 防止的问题 | 优先级 |
| --- | --- | --- | --- | --- |
| `MOL-WIRE-01` | - [x] 使用固定类型 `Uint64`（`61 CKB`）与 `OutPoint` 结构体编码并输入截断/超长字节 | 字节逐位等于手写小端字面量；截断/超长输入返回 `TotalSizeNotMatch` | 定长类型字节序或长度校验漂移 | P0 |
| `MOL-WIRE-02` | - [x] 构造空/非空 `FixVec` 与 `DynVec`，并注入非单调偏移、越界偏移与错误 `total_size` | 合法帧严格等于规范偏移表；所有畸形变体均被 `from_slice` 拒绝 | 向量偏移表越界或非单调绕过 | P0 |
| `MOL-WIRE-03` | - [x] 用携带尾随扩展字段的 `ScriptV2` 字节分别调用 `ScriptReader` 的严格与兼容解码，并篡改第 4 字段偏移 | 严格模式报 `FieldCountNotMatch`；兼容模式放行并正确读取已知字段且 `has_extra_fields()==true`；篡改尾偏移即使兼容模式也拒绝 | 兼容模式破坏前向兼容或漏检尾随畸形偏移 | P0 |
| `MOL-WIRE-04` | - [x] 校验空/非空/畸形 `Option` 与带自定义 ID（`Script: 100`）的 `Union`（含未知 ID `101` 与 `<4B` 截断） | 空 `Option` 为 0 字节、合法自定义 ID 返回 `100`；未知 ID 返回 `UnknownItem(_, 3, 101)`，截断输入拒绝 | 自定义 Union ID 编码错位或未知 ID 逃逸 | P0 |
| `MOL-WIRE-05` | - [x] 调用 `molecule::integer` 的 `wire_bytes` 与 `pack_fixvec` 验证 LE/BE/负数两补码及错误长度/零宽度 | 输出与手写字面量逐位一致；错长报 `IntegerError::Size`，零宽报 `IntegerError::ZeroWidth` | 整数辅助库字节序或长度边界错误 | P0 |
| `MOL-WIRE-06` | - [x] 由 `moleculec --language c` 生成 `ckb_sample.h` 并用 `gcc -std=c11` 编译运行 C 校验程序消费 Rust 编码的 `Envelope` 并重建 `Script` | C 端 `MolReader_Envelope_verify(..., false)` 通过且字段值吻合；C 重建的 `Script` 与 Rust 编码逐字节一致 | Rust 与 C 绑定线格式分歧 | P0 |
| `MOL-WIRE-07` | - [x] 用 `gcc -std=c11` 直接编译运行包含 `bindings/c/include/molecule_integer.inc` 的测试，验证 1/2/4/8/16B LE/BE 读写、`mol_uint128_compare`/`mol_int128_compare`（含负数与重叠缓冲）及非法长度/溢出报错 | 所有合法读写与 128 位有符号/无符号比较结果符合手写预期；错长报 `MOL_ERR_TOTAL_SIZE`，高位溢出报 `MOL_ERR_DATA` | C 端整数运行时字节序、符号比较或缓冲重叠错误 | P1 |
| `MOL-NOSTD-01` | - [x] 在隔离临时 Cargo 工程中以 `default-features = false, features = ["bytes_vec"]` 编译真实 `#![no_std]` + `alloc` 代码并运行编解码 | `no_std + bytes_vec` 编译通过且核心编解码、校验、十六进制输出全部正确 | CKB 链上脚本 `no_std + bytes_vec` 特性回归破坏 | P0 |
| `MOL-NOSTD-02` | - [x] 对比 `no_std + bytes_vec` 与默认 `std` 对同一复合 `Envelope` 的序列化字节及 `hex_string` 输出 | 两者 wire 字节与 hex 字符串 100% 逐位一致 | `bytes` 与 `bytes_vec` 后端线格式或格式化分歧 | P0 |
| `MOL-CKB-01` | - [x] 使用真实 `moleculec` 编译冻结的下游 CKB `blockchain.mol` 与 `extensions.mol` 为 Rust、C、LazyReader 与 JSON IR | 全部导出成功、IR 可被 `IntermediateFormat::JSON::recover` 无损恢复且生成 C 头文件通过 `gcc -fsyntax-only -std=c11` | 上游改动破坏 CKB 核心生产 schema 编译 | P0 |
| `MOL-CKB-02` | - [x] 用 CKB `blockchain.mol` 生成的 C 绑定编译运行，对标准 CKB `Script`/`OutPoint`/`CellOutput` 线格式进行严格验证与字段读回 | C 端严格校验通过且读出的 `capacity`、`hash_type`、`args` 与手写 CKB 交易线字面量逐字节一致 | Molecule 改动导致 CKB 生产交易线格式不兼容 | P0 |
<!-- TEST-CASES-END -->

## 测试树

<!-- TEST-TREE-BEGIN -->
- Molecule 核心 Wire 规范与跨实现契约
  - 定长数组与结构体规范布局及长度拒绝：MOL-WIRE-01 [primary] -> SPEC-01
  - 定长/变长向量偏移表与畸形偏移拒绝：MOL-WIRE-02 [primary] -> SPEC-01
  - Table 严格/兼容校验与畸形尾偏移拒绝：MOL-WIRE-03 [primary] -> SPEC-02
  - Option 与自定义 ID Union 校验：MOL-WIRE-04 [primary] -> SPEC-01
  - Rust `molecule::integer` 标量/向量辅助与边界错误：MOL-WIRE-05 [primary] -> SPEC-03
  - Rust ↔ C11 生成绑定双向线格式互操作：MOL-WIRE-06 [primary] -> SPEC-04
  - C 端 `molecule_integer.inc` 8–128 位读写、有符号比较与错长溢出拦截：MOL-WIRE-07 [primary] -> SPEC-03
  - `no_std + alloc + bytes_vec` 独立编译与编解码正确性：MOL-NOSTD-01 [primary] -> SPEC-05
  - `no_std + bytes_vec` 与 `std` 线格式和 hex 输出逐字节一致：MOL-NOSTD-02 [primary] -> SPEC-05
  - 下游 CKB `blockchain.mol` + `extensions.mol` 全目标生成与 C11 编译：MOL-CKB-01 [primary] -> SPEC-06
  - 下游 CKB `blockchain.mol` 线格式 C11 严格校验与字段读回：MOL-CKB-02 [primary] -> SPEC-06
  - 物理大端主机与 32 位 `usize` 字长截断语义：[not_applicable] — 宿主为 64 位小端 `x86_64`，由上游跨架构 CI/单测覆盖
<!-- TEST-TREE-END -->

## Spec

### SPEC-01：基础与复合 Molecule 类型必须严格遵守规范线格式并拒绝畸形帧
- Condition: 任意定长类型、向量、可选值或联合体字节输入
- Expected: 合法编码与规范偏移/长度公式逐位一致；截断、超长、非单调偏移、越界偏移及未知 Union ID 必须被拒绝
- Observable: `from_slice` 返回 `Ok` 或明确 `VerificationError` 变体
- Basis: `nervosnetwork/molecule` `docs/encoding_spec.md`
- Source: explicit
- Testing: required

### SPEC-02：Table 兼容模式允许合法尾部扩展字段，但不得放过畸形偏移
- Condition: 使用比 schema 更多字段的 Table 字节输入 `from_slice` 与 `from_compatible_slice`
- Expected: 严格模式报 `FieldCountNotMatch`；兼容模式接受合法扩展字段并标记 `has_extra_fields()`，但尾随偏移越界仍必须拒绝
- Observable: `ScriptReader::from_slice` / `from_compatible_slice` 返回值与字段读取结果
- Basis: `nervosnetwork/molecule` `docs/encoding_spec.md`
- Source: explicit
- Testing: required

### SPEC-03：Rust 与 C 整数运行时必须与宿主端序无关并拒绝非法宽度或溢出
- Condition: LE/BE 1–16 字节有符号/无符号整数输入及错长/零宽/溢出输入
- Expected: 解码/编码字节与标准两补码 LE/BE 字面量一致；错长/溢出返回明确错误码，128 位有符号比较不依赖非标准整数类型
- Observable: `molecule::integer::*` 与 `molecule_integer.inc` 函数返回码与输出字节
- Basis: `nervosnetwork/molecule#120`、`bindings/rust/src/integer.rs`、`bindings/c/include/molecule_integer.inc`
- Source: explicit
- Testing: required

### SPEC-04：Rust 与 C 生成绑定对同一 schema 必须产生完全一致的规范线格式
- Condition: 同一 `.mol` schema 分别用 `moleculec --language rust` 与 `--language c` 生成并编译
- Expected: Rust 构建的对象可被 C 严格校验并读回原字段；C 重建的对象字节与 Rust 逐位相同
- Observable: `gcc -std=c11` 编译运行退出码为 0 且 `memcmp == 0`
- Basis: `nervosnetwork/molecule` `README.md` 与 `docs/encoding_spec.md`
- Source: explicit
- Testing: required

### SPEC-05：`no_std + bytes_vec` 必须可独立编译并与 `std` 产生完全等价的输出
- Condition: 在 `#![no_std]` + `alloc` 环境下启用 `default-features = false, features = ["bytes_vec"]`
- Expected: 编译零错误且编解码线字节、`hex_string` 输出与默认 `std` 逐位一致
- Observable: 隔离 Cargo 工程构建与运行退出码及 stdout 字节比对
- Basis: `nervosnetwork/molecule` `README.md`（Use in CKB scripts）
- Source: explicit
- Testing: required

### SPEC-06：真实下游 CKB 核心 schema 必须保持无漂移编译与线格式兼容
- Condition: 使用被测 `moleculec` 编译冻结的 CKB `blockchain.mol` 与 `extensions.mol`
- Expected: Rust/C/LazyReader/JSON IR 导出与 `recover` 全绿，C 头文件通过严格 C11 检查且能正确校验 CKB 规范对象线字节
- Observable: `moleculec` 与 `gcc -std=c11` 退出码及 C 校验输出
- Basis: `nervosnetwork/ckb` `util/gen-types/schemas/{blockchain,extensions}.mol`
- Source: explicit
- Testing: required

## 验证设计

- 独立预期：所有数值/结构均以手写 LE/BE 字节字面量、`memcmp` 跨语言互验（Rust ↔ C）及跨特性互验（`std` ↔ `no_std + bytes_vec`）作为独立 Oracle，不以同一实现自编自解代替。
- 实际入口与观察：直接调用公开 `molecule` crate、`moleculec` 可执行文件、`gcc -std=c11` 与独立 `cargo run` 子工程，断言退出码、错误枚举与完整输出字节。
- 证明边界：覆盖 Linux x86_64 宿主下的 `L1`–`L5`（公开库、生成代码、`no_std`、真实 C11 编译与 CKB 生产 schema）；物理大端与 32 位宿主由跨平台 CI/单测补齐。
