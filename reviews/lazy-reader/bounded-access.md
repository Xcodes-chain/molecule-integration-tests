# Lazy Reader 有界访问与短读重试用例

## 导读

- **这个模块要验证什么**：验证 `molecule::lazy_reader` 在分片短读数据源（如每次仅返回 1 字节的 CKB syscall/流式源）、0 字节停滞、越界切片、偏移溢出以及畸形 `DynVec` 场景下的安全性与正确性，并端到端验证 `moleculec --language rust-lazy-reader` 生成的复杂嵌套类型绑定。
- **行为变化**：固化 `nervosnetwork/molecule#117`（偏移越界校验）、`#118`（Rust lazy reader 生成绑定修复）与 `#120`（`DataSource::read_at` 短读重试 + 有界 `Cursor` + 整数懒读辅助）的长期集成回归。
- **最怕出什么问题**：数据源短读导致静默截断或读出脏零字节、0 字节短读触发无限死循环、逻辑子切片越界触发底层越界 I/O、或生成绑定与规范线格式不一致。
- **能测到什么**：通过注入 1 字节分片与 0 字节停滞 `Read` 数据源，在缓存（`<=2048B`）与非缓存（`>2048B`）双路径上验证 `Cursor`、`rust-lazy-reader` 生成绑定与 `molecule::integer` 懒读辅助函数。

依据：`nervosnetwork/molecule#117`、`#118`、`#120`、`bindings/rust/src/lazy_reader*`、`bindings/rust/src/integer.rs`。

## 需要你决定

- 无

## 用例

<!-- TEST-CASES-BEGIN -->
| 用例 | 场景 | 预期结果 | 防止的问题 | 优先级 |
| --- | --- | --- | --- | --- |
| `MOL-LAZY-01` | - [x] 在缓存（17B）与非缓存（`MAX_CACHE_SIZE + 29`）尺寸下使用 1B 分片 `Read` 与 0B 停滞 `Read` 调用 `Cursor::read_exact_at` | 1B 分片重试直至读满全部预期字节；0B 停滞不超过 2 次调用即返回 `AccessError::NoProgress { completed: 0, required: 8 }` | 短读截断数据或 0B 短读死循环挂起 | P0 |
| `MOL-LAZY-02` | - [x] 在有界子切片上执行超界读、`usize::MAX` 偏移溢出切片，并对 `offset1 > total_size` 的畸形 2 项 `DynVec` 调用 `verify(false)` | 超界读在 0 次底层 I/O 前返回 `AccessError::Bounds` 且不改写目标缓冲区；溢出返回 `AccessError::Overflow`；畸形 `DynVec` 校验失败 | 逻辑边界被绕过触发越界读或整数溢出 | P0 |
| `MOL-LAZY-03` | - [x] 在 1B 分片数据源上用 `rust-lazy-reader` 生成的 `Envelope` 严格校验并读取嵌套 `CellOutput`/`Script`/自定义 ID `100` `Payload`/`BytesOpt`/`Uint64Vec`/`BytesVec` | `verify(false)` 通过，所有标量、字节、数组与联合体字段读出值与构造原值逐项一致 | `rust-lazy-reader` 生成绑定字段偏移或自定义 Union 拆包错误 | P0 |
| `MOL-LAZY-04` | - [x] 在 1B 分片数据源上调用 `read_wire_bytes`、`read_optional_wire_bytes`、`read_fixed_field`、`read_array_item`、`read_fixvec_item` 及错长/越界/零宽负例 | 合法读返回手写预期字节；错长返回 `IntegerError::Size`，越界返回 `OutOfBound`，零宽返回 `IntegerError::ZeroWidth` | 懒读整数辅助函数错位或漏检边界 | P1 |
<!-- TEST-CASES-END -->

## 测试树

<!-- TEST-TREE-BEGIN -->
- Lazy Reader 有界读取与生成绑定
  - 缓存/非缓存路径 1B 短读重试与 0B 停滞终止：MOL-LAZY-01 [primary] -> SPEC-01
  - 子切片边界前置拦截、偏移溢出与畸形 `DynVec` 校验拒绝：MOL-LAZY-02 [primary] -> SPEC-02
  - 生成的 `rust-lazy-reader` 嵌套对象遍历（含自定义 Union ID 100）：MOL-LAZY-03 [primary] -> SPEC-03
  - `molecule::integer` 懒读辅助函数与负向错误码：MOL-LAZY-04 [primary] -> SPEC-04
<!-- TEST-TREE-END -->

## Spec

### SPEC-01：短读必须重试至完整字节，0 字节无进展必须有界失败
- Condition: `Read::read` 每次仅返回部分字节（`1..len`）或返回 `Ok(0)`
- Expected: 部分读透明重试至读满目标缓冲区；连续返回 `0` 字节立即返回 `AccessError::NoProgress` 而非死循环
- Observable: 目标缓冲区字节、调用计数与 `Result` 错误变体
- Basis: `nervosnetwork/molecule#120`、`bindings/rust/src/lazy_reader.rs`
- Source: explicit
- Testing: required

### SPEC-02：逻辑边界与偏移溢出必须在触发底层 I/O 前拒绝，畸形 `DynVec` 偏移必须校验失败
- Condition: 超出 `Cursor::size` 的读、`offset + size` 溢出、或 `DynVec` 项偏移超过 `total_size`
- Expected: 底层 `Read` 调用次数保持为 0、输出缓冲未被污染、返回 `Bounds`/`Overflow`；`verify_dynvec` 返回 `Err`
- Observable: `Read` 调用计数器、缓冲哨兵字节 `0x55` 与 `verify` 返回结果
- Basis: `nervosnetwork/molecule#117`、`#120`
- Source: explicit
- Testing: required

### SPEC-03：`rust-lazy-reader` 生成绑定必须在分片短读下与普通 Rust 绑定语义一致
- Condition: 使用普通 Rust 绑定编码的嵌套 `Envelope` 喂入 1B 分片 `Cursor`
- Expected: 懒读 `verify(false)` 通过，所有嵌套字段、数组项、可选值与自定义 ID 联合体读回原值
- Observable: 各字段解码值与原始输入逐项断言
- Basis: `nervosnetwork/molecule#118`、`tools/codegen/src/generator/languages/rust_lazy_reader/`
- Source: explicit
- Testing: required

### SPEC-04：`molecule::integer` 懒读辅助必须严格校验宽度、边界与零宽
- Condition: 经 1B 分片 `Cursor` 读取定长标量、可选标量、结构体固定字段、数组项与定长向量项
- Expected: 合法输入返回精确 LE/BE 字节；错长/越界/零宽返回对应 `IntegerError` 变体
- Observable: 字节数组返回值与 `IntegerError` 枚举
- Basis: `nervosnetwork/molecule#120`、`bindings/rust/src/integer.rs`
- Source: explicit
- Testing: required

## 验证设计

- 独立预期：使用带调用计数器的自定义 `FragmentedSource`（每次 1B）与 `ZeroStallSource`（断言调用 `<= 8` 次防死循环），并以哨兵缓冲 `0x55` 与手写字节字面量校验。
- 实际入口与观察：通过公开 `Cursor`、`ckb_sample_lazy::Envelope` 与 `molecule::integer::read_*` 执行，检查返回值、错误变体和底层 `Read` 计数。
- 证明边界：覆盖 `L1`/`L2` 完整懒读运行时与生成绑定行为。
