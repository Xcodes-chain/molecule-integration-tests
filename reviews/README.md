# Molecule Single-Module Test Area Map

Source repository: [`nervosnetwork/molecule`](https://github.com/nervosnetwork/molecule).
Full multi-matrix agent design: [`docs/molecule-test-agent-framework.md`](../docs/molecule-test-agent-framework.md).

**Add coverage by module.** Choose the behavior's area below, inspect existing specs/cases, update the review document first (`Spec → 测试树 → 用例`), and map automated tests via `// TEST-MAP: <CASE-ID>`.

| Area | Responsibility | Boundary | Entry points | Observable outcomes | Review document |
| --- | --- | --- | --- | --- | --- |
| Wire 规范、跨绑定与下游契约 | 验证核心类型 wire 编码、strict/compatible 校验、`molecule::integer`、Rust↔C11 互操作、`no_std`+`bytes_vec` 特性与真实 CKB 下游 schema 契约 | 包含 Rust/C 公开运行时、生成绑定编译及下游 schema 兼容性；不包含编译器文件系统与插件协议 | 生成的 Rust/C 绑定、`molecule` crate、`bindings/c/include/`、`gcc -std=c11` | 字节级符合 encoding spec、畸形输入返回确定错误、Rust/C/`no_std` 三方字节等价 | [`reviews/wire/canonical-and-compat.md`](wire/canonical-and-compat.md) |
| Lazy Reader 有界访问 | 验证 `Cursor` 分片短读重试、0 字节停滞防死循环、越界/溢出拦截及 `rust-lazy-reader` 生成绑定遍历 | 包含 `molecule::lazy_reader` 与 `molecule::integer` 懒读辅助；不包含普通全内存 `Entity` 编码 | `Cursor` + 自定义 `Read`、`rust-lazy-reader` 生成绑定 | 分片读透明成功、0 字节返回 `NoProgress`、越界不触发 I/O、复杂嵌套遍历与普通绑定等价 | [`reviews/lazy-reader/bounded-access.md`](lazy-reader/bounded-access.md) |
| Codegen 原子输出与 FS 属性 | 验证目录输出原子替换、相同内容 no-op、硬链接保护、权限与软链接保持、路径穿越拦截及 `Input::Intermediate` 落盘 | 聚焦 `Compiler::output_dir` 与 POSIX 文件系统；特权 xattr 与非 Linux 平台属性分支归上游单测 | `molecule_codegen::Compiler::output_dir()` | `ino`/`mtime`/`mode`/`nlink`/symlink 与目录文件集合精确满足不变量 | [`reviews/output/atomic-replace.md`](output/atomic-replace.md) |
| CLI、IR v2、Sidecar、插件协议与 Hex 格式化 | 验证 `moleculec` 多文件 import、内置插件一致性、18 种显式 `integer`、SHA-256 sidecar、`--wire-only`、契约校验、自定义插件能力协商/超时及 `faster-hex 2.1` 零分配格式化 | 聚焦真实 `moleculec` 进程、mock 插件 IPC 与生成代码格式化；64 MiB 内存边界与 Windows JobObject 归上游单测 | `moleculec` CLI、内置/mock 插件可执行文件、`molecule::fmt_hex` | 退出码、JSON/YAML IR 字段、错误码 `E_*`、超时终止无残留进程、`Display`/`LowerHex` 逐字节一致 | [`reviews/cli/codegen-and-plugins.md`](cli/codegen-and-plugins.md) |
