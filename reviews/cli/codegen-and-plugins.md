# CLI、IR v2、元数据 Sidecar、插件协议与 Hex 格式化用例（基线 + PR `#122` + PR `#123`）

## 导读

- **这个模块要验证什么**：通过真实 `moleculec` 可执行文件、内置/自定义 mock 插件进程和生成代码编译，端到端验证多文件 `import` 编译、负向诊断、PR `#122`（18 种显式 `integer` 语法、SHA-256 `--type-metadata` sidecar、IR v2 与 `--wire-only` 兼容、`--check-integer-contract`、CLI 插件能力协商与 `--plugin-timeout` 强杀）以及 PR `#123`（`faster-hex 2.1` 零分配 `molecule::fmt_hex` 与 `no_std` 256B 分块格式化输出逐字节一致）。
- **行为变化**：`#122` 新增显式整数前端、sidecar、IR v2、契约校验与有界插件协议，同时保持无整数 legacy schema 与 v1 插件兼容；`#123` 将生成的 `Display`/`LowerHex` 改为直接调用 `molecule::fmt_hex`，消除临时 `String` 分配与 `bytes_vec` 克隆。
- **最怕出什么问题**：旧 schema IR 意外漂移、篡改 schema 却通过 sidecar 校验、旧 v1 插件静默丢失整数语义、挂起插件耗尽 CI 且遗留孤儿进程、或 `#123` 零分配 `fmt_hex` 在长输入（>128B/256B）或 `no_std` 下与旧格式输出不一致。
- **能测到什么**：真实运行 `moleculec` 与 mock 插件进程、在 `master` vs `pr-122` / `pr-123` 之间做红绿对照，并在独立 `std` 与 `no_std` 工程中逐字节比对 `Display`/`LowerHex`/`hex_string` 输出。
- **测不到的**：`MAX_GENERATED_CODE`（64 MiB）精确阈值内存炸弹（避免 CI 频繁分配大缓冲）与 Windows `JobObject`/相对路径分支，已在上游 PR `#122` `@zhangsoledad` 建议由单测锁定。

依据：`nervosnetwork/molecule` `tools/compiler/`、`tools/codegen/`、`nervosnetwork/molecule#122`、`nervosnetwork/molecule#123`。

## 需要你决定

- 无

## 用例

<!-- TEST-CASES-BEGIN -->
| 用例 | 场景 | 预期结果 | 防止的问题 | 优先级 |
| --- | --- | --- | --- | --- |
| `MOL-CLI-01` | - [x] 用 `moleculec --language - --format json/yaml` 连续两次编译多文件 `import` schema 并调用 `IntermediateFormat::recover` | 两次 JSON 输出逐字节一致，JSON/YAML 均成功恢复为有效 AST | IR 导出不确定性或导入图反序列化破坏 | P0 |
| `MOL-CLI-02` | - [x] 分别运行 `moleculec --language rust/c/rust-lazy-reader` 并与 `molecule_codegen::Compiler` 直接库调用输出比对 | 三种语言的 CLI stdout 与库输出 100% 逐字节相同 | CLI 插件管线与库 API 输出分歧 | P0 |
| `MOL-CLI-03` | - [x] 向 `moleculec` 输入不存在文件、语法错误、未定义类型、循环 import、非法 `--format` 组合及缺失插件 | 全部返回非零退出码并输出清晰 stderr 诊断 | 异常输入静默成功或崩溃无诊断 | P1 |
| `MOL-CLI-04` | - [x] 对 `moleculec --language c` 生成的 `ckb_sample.h` 运行 `gcc -fsyntax-only -std=c11 -Wall -Wextra -Wno-unused-parameter -Werror` | 零警告零错误通过 C11 语法检查 | C 代码生成器产出非法语法或编译警告 | P0 |
| `MOL-PR122-01` | - [x] 编译包含全部 18 种规范 `integer Name = <spec>;` 声明的 schema 为 JSON IR | 导出 `ir_version=2`、`required_features=["logical-integer-v1"]`、18 条精确 `logical_types` 且 `wire_ir.declarations` 降级为 `[byte; N]` | 显式整数语法缺失、位宽/端序映射错误或破坏 wire 降级 | P0 |
| `MOL-PR122-02` | - [x] 编译非法整数规格 `u8be`/`i8be`/`u24`/`u256`/`u08`/`f64` | 全部失败并返回对应 `E_INT_TYPE` 或 `E_INT_WIDTH` | 非法整数位宽或单字节大端规格漏检 | P0 |
| `MOL-PR122-03` | - [x] 编译无整数 legacy schema，以及对整数 schema 使用 `--wire-only`（含与 `--language rust` 联用负例） | 无整数 schema 保持 v1 wire IR；`--wire-only` 剥离语义扩展且 `declarations` 与等价数组 schema 一致；非 `-` 语言报错 | 破坏旧 schema v1 兼容或 `--wire-only` 语义泄漏 | P0 |
| `MOL-PR122-04` | - [x] 使用 `--type-metadata` 校验合法 SHA-256 sidecar，以及篡改哈希、错宽、非数组目标、未知 JSON 字段 4 类负例 | 合法 sidecar 与原生 `integer` 产出等价 `wire_ir.declarations`；4 类负例分别报 `E_META_SCHEMA`/错宽/`E_INT_TARGET`/`E_META_JSON` | sidecar 未绑定源码哈希或误标非数组类型 | P0 |
| `MOL-PR122-05` | - [x] 编译多文件 `import` 整数 schema 图（`common_ints.mol` + `tx_envelope.mol`） | `sources.modules` 包含全部模块且 `logical_types[*].schema` 精确归属到各自 `.mol` 文件 | 跨文件导入丢失整数类型归属信息 | P1 |
| `MOL-PR122-06` | - [x] 使用 `--check-integer-contract` 校验匹配 schema，以及端序/符号/位宽/删减 4 类漂移 schema | 匹配 schema 通过；全部 4 类漂移均失败并报 `E_INT_CONTRACT` | 已发布整数契约发生静默破坏性变更 | P0 |
| `MOL-PR122-07` | - [x] 使用自定义 mock 插件（完整 v2、旧 v1、缺 `u128be` 的局部 v2）测试 `moleculec --language <mock>` 能力协商 | 完整 v2 收到 IR v2 成功；v1 仅对无整数 schema 回退成功、遇整数报 `E_PLUGIN_CAPABILITY`；局部 v2 缺 `u128be` 报 `E_PLUGIN_CAPABILITY` | 不支持整数的插件静默生成错误绑定 | P0 |
| `MOL-PR122-08` | - [x] 使用挂起 30 秒的 mock 插件并传入 `--plugin-timeout 1` | 8 秒内返回非零并报 `E_PLUGIN_GENERATION` 超时错误，无残留子进程 | 失控插件永久阻塞编译器进程 | P0 |
| `MOL-PR123-01` | - [x] 检查 `pr-123` 下 `moleculec --language rust` 生成代码对 byte `Array`/`FixVec` 的 `Display` 与 `LowerHex` 实现 | 生成代码调用 `molecule::fmt_hex` 且不再调用 `hex_string` 临时分配 | 代码生成器未切换到零分配 `fmt_hex` | P0 |
| `MOL-PR123-02` | - [x] 在隔离工程中编译运行 `pr-123` 生成的 Rust 绑定（覆盖 0/1/32/128/129/257/4096B byte `Array` 与 `FixVec`）并比对 `Display`/`{:x}`/`{:#x}` 与独立手算 hex | 所有长度和格式标志的输出与独立 hex Oracle 100% 一致（含 `Hex(0x...)` 与空值） | `faster-hex 2.1` 或 `fmt_hex` 在边界长度/标志下格式漂移 | P0 |
| `MOL-PR123-03` | - [x] 在独立 `#![no_std]` + `alloc`（关闭 `std`、启用 `bytes_vec`）工程中测试 `molecule::fmt_hex`（跨越 128B/256B 栈分块边界）与 `hex_string` | `no_std` 256B 栈分块格式化在 0/1/127/128/129/256/513B 下与独立 hex Oracle 逐字节一致 | `no_std` 栈分块逻辑截断、重复或边界错位 | P0 |
| `MOL-PR123-04` | - [x] 直接对比 `master`（旧 `faster-hex 0.6`）与 `pr-123`（`faster-hex 2.1` + `fmt_hex`）生成的 Rust 绑定对同一 `Envelope` 执行 `format!("{}", ...)`、`format!("{:x}", ...)`、`format!("{:#x}", ...)` | 新旧版本全部格式化输出字符串逐字节完全一致 | 升级 `faster-hex 2.1` 引入外部可见字符串不兼容变化 | P1 |
<!-- TEST-CASES-END -->

## 测试树

<!-- TEST-TREE-BEGIN -->
- `moleculec` CLI 基线、IR v2 插件协议与 Hex 格式化
  - 多文件 `import` 确定性 IR 导出与 `recover`：MOL-CLI-01 [primary] -> SPEC-01
  - 内置插件 `rust`/`c`/`rust-lazy-reader` 与库 API 逐字节一致：MOL-CLI-02 [primary] -> SPEC-01
  - 负向 CLI 与 schema 错误诊断：MOL-CLI-03 [primary] -> SPEC-01
  - C 头文件严格 C11 语法检查：MOL-CLI-04 [primary] -> SPEC-01
  - PR `#122` 显式整数语法、Sidecar、契约与插件协议
    - 18 种规范整数编译为 IR v2 与 `[byte; N]` 降级：MOL-PR122-01 [primary] -> SPEC-02
    - 非法整数规格错误码拒绝：MOL-PR122-02 [primary] -> SPEC-02
    - Legacy IR v1 兼容与 `--wire-only` 语义剥离：MOL-PR122-03 [primary] -> SPEC-02
    - SHA-256 `--type-metadata` sidecar 正负向校验：MOL-PR122-04 [primary] -> SPEC-03
    - 多文件 `import` 整数 owner 归属：MOL-PR122-05 [primary] -> SPEC-03
    - `--check-integer-contract` 四类契约漂移拦截：MOL-PR122-06 [primary] -> SPEC-03
    - 自定义 CLI 插件 v2/v1/局部能力协商：MOL-PR122-07 [primary] -> SPEC-04
    - `--plugin-timeout` 挂起插件进程组强杀：MOL-PR122-08 [primary] -> SPEC-04
    - 64 MiB 输出炸弹精确阈值与 Windows JobObject：[not_applicable] — 避免 CI 大内存分配及跨 OS 限制，已于 PR `#122` `@zhangsoledad` 建议由单测覆盖
  - PR `#123` `faster-hex 2.1` 零分配 `fmt_hex` 格式化
    - 生成代码切换为 `molecule::fmt_hex`：MOL-PR123-01 [primary] -> SPEC-05
    - `std` 下多长度（0–4096B）`Display`/`{:x}`/`{:#x}` 与独立 Oracle 一致：MOL-PR123-02 [primary] -> SPEC-05
    - `no_std` 256B 栈分块跨边界格式化一致性：MOL-PR123-03 [primary] -> SPEC-05
    - `master` vs `pr-123` 对复合 `Envelope` 格式化输出零漂移：MOL-PR123-04 [primary] -> SPEC-05
<!-- TEST-TREE-END -->

## Spec

### SPEC-01：`moleculec` CLI 必须与库 API 保持一致并清晰诊断非法输入
- Condition: 合法多文件 schema 与缺失/语法错/未定义/循环 import/缺失插件等非法调用
- Expected: 合法调用输出确定性 IR 且插件输出等于库 API；非法调用非零退出并输出错误诊断
- Observable: 进程退出码、stdout 字节与 stderr 文本
- Basis: `nervosnetwork/molecule` `tools/compiler/`
- Source: explicit
- Testing: required

### SPEC-02：显式整数语法必须支持全部 18 种规范并保持无整数 legacy v1 兼容
- Condition: 声明 18 种合法或非法整数类型及使用 `--wire-only`
- Expected: 合法整数导出 IR v2 并降级 `[byte; N]`；非法规格报 `E_INT_TYPE`/`E_INT_WIDTH`；无整数与 `--wire-only` 保持 wire v1 形状
- Observable: `moleculec` JSON 输出与 stderr 错误码
- Basis: `nervosnetwork/molecule#122`
- Source: explicit
- Testing: required

### SPEC-03：元数据 Sidecar 与整数契约校验必须严格防止源码篡改与语义漂移
- Condition: 传入 `--type-metadata` 或 `--check-integer-contract` 及各类篡改/漂移输入
- Expected: SHA-256 不匹配报 `E_META_SCHEMA`，非数组报 `E_INT_TARGET`，未知键报 `E_META_JSON`，契约漂移报 `E_INT_CONTRACT`
- Observable: `moleculec` 退出码、JSON 输出与错误码
- Basis: `nervosnetwork/molecule#122`
- Source: explicit
- Testing: required

### SPEC-04：CLI 插件必须执行严格能力协商与有界超时终止
- Condition: 配置自定义 `moleculec-<lang>` mock 插件（v2/v1/局部能力/挂起 30s）
- Expected: 能力匹配时正常透传 IR v2；不匹配报 `E_PLUGIN_CAPABILITY`；超时按 `--plugin-timeout` 中止并报 `E_PLUGIN_GENERATION`
- Observable: 插件回显内容、退出码、墙钟耗时与零残留进程
- Basis: `nervosnetwork/molecule#122`
- Source: explicit
- Testing: required

### SPEC-05：`faster-hex 2.1` 与 `molecule::fmt_hex` 必须在 `std`/`no_std` 与跨边界长度下保持完全向后兼容的格式输出
- Condition: 使用 `pr-123` 生成的 Rust 绑定及 `molecule::fmt_hex` 在 `std` 与 `no_std + bytes_vec` 下格式化 0B–4096B 数据
- Expected: 生成代码使用 `molecule::fmt_hex`，所有长度与格式标志的输出与独立 hex Oracle 及 `master` 旧实现逐字节相同
- Observable: 子工程编译与运行输出的格式化字符串比对
- Basis: `nervosnetwork/molecule#123`
- Source: explicit
- Testing: required

## 验证设计

- 独立预期：使用独立 SHA-256、独立小写 hex 编码器、隔离 mock shell 插件及 `master` 冻结基线输出作为独立 Oracle。
- 实际入口与观察：全部通过真实 `moleculec` 进程、隔离 Cargo 子工程（`std` & `no_std`）与 `gcc` 执行，断言退出码、错误码与完整字符串/JSON 结构。
- 证明边界：覆盖 Linux x86_64 下的 `L1`–`L4` 完整 CLI/插件/格式化行为；64 MiB 精确阈值与 Windows 进程清理归上游单测。
