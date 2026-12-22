# Codegen 原子目录输出与文件元数据保护用例（PR `#121`）

## 导读

- **这个模块要验证什么**：验证 `molecule_codegen::Compiler::output_dir()` 在真实 POSIX 文件系统上将生成代码写入目标目录时的原子性与安全性，确保相同内容重复生成不改写文件、内容变更通过同目录临时文件原子替换、不破坏多硬链接目标、保留权限与软链接、拒绝路径穿越 `namespace`、以及支持 `Input::Intermediate` 直接落盘。
- **行为变化**：修复前（`master` `fe82392`）使用 `OpenOptions::truncate(true)` 原地截断覆盖（破坏硬链接、每次重写改 `mtime`），且 `Input::Intermediate + Output::Directory` 直接 `Option::unwrap()` panic；修复后（`nervosnetwork/molecule#121`）改为缓冲校验 + 同目录原子重命名 + 元数据保留 + `valid_namespace` 拦截。
- **最怕出什么问题**：写入中途失败留下半截损坏源码、静默写坏共享硬链接、替换后丢失自定义权限或覆盖掉软链接、恶意 IR 的 `../` 写到输出目录外、或残留临时 staging 文件。
- **能测到什么**：在真实 Linux 文件系统上通过 `stat`（`ino`/`mtime`/`nlink`/`mode`）、`symlink_metadata`、硬链接双路径内容对比及恶意 IR 构造验证全部 8 项行为。
- **测不到的**：需 `CAP_SYS_ADMIN`/`CAP_SETFCAP` 的 Linux `security.{capability,ima,evm}` 扩展属性分支，以及 macOS (`fcopyfile`/`acl_*`)、FreeBSD/NetBSD (`extattr`)、OpenBSD/DragonFly (`statfs`)、Windows (`Temporary` 句柄释放顺序与相对 symlink) 平台分支。

依据：`nervosnetwork/molecule#121`、`tools/codegen/src/compiler.rs`、`tools/codegen/src/output.rs`。

## 需要你决定

- 无

## 用例

<!-- TEST-CASES-BEGIN -->
| 用例 | 场景 | 预期结果 | 防止的问题 | 优先级 |
| --- | --- | --- | --- | --- |
| `MOL-PR121-01` | - [x] 对相同 schema 间隔 50ms 连续两次调用 `Compiler::output_dir()` | 两次调用均成功，目标文件 `ino` 与 `(mtime, mtime_nsec)` 保持完全不变 | 相同生成内容触发无意义重建/mtime 抖动 | P0 |
| `MOL-PR121-02` | - [x] 修改 schema 后再次调用 `Compiler::output_dir()` | 输出文件更新为完整新代码、`ino` 变为新 inode，输出目录内仅存在目标文件、零临时文件残留 | 非原子原地截断或临时 staging 文件泄漏 | P0 |
| `MOL-PR121-03` | - [x] 为已有输出文件创建第二条硬链接（`nlink == 2`），修改 schema 后再次调用 `Compiler::output_dir()` | 返回包含 `E_OUTPUT` 的错误，且原路径与兄弟硬链接内容均保持旧内容完好 | 静默覆盖多硬链接文件导致意外篡改共享文件 | P0 |
| `MOL-PR121-04` | - [x] 预先将输出文件权限设为 `0o640`，修改 schema 后执行原子替换 | 文件内容更新为新代码且替换后权限仍精确保持 `0o640` | 原子重命名丢失原有 Unix 文件权限 | P1 |
| `MOL-PR121-05` | - [x] 在输出目录放置指向 `../real/target.rs` 的软链接，修改 schema 后调用 `Compiler::output_dir()` | 输出目录内软链接本身仍为 symlink 不被覆盖，真实目标文件内容已原子更新 | 原子 rename 直接顶掉符号链接本身 | P1 |
| `MOL-PR121-06` | - [x] 构造 `namespace` 为 `"../escaped_output"` 的恶意 JSON IR 喂入 `Input::Intermediate + Output::Directory` | 返回包含 `E_OUTPUT` 的错误，父目录不产生 `escaped_output.rs` | 恶意 IR 路径穿越写到输出目录之外 | P0 |
| `MOL-PR121-07` | - [x] 将合法 JSON IR 喂入 `Input::Intermediate + Output::Directory` | 返回 `Ok(())` 且无 panic，输出目录正确落盘 `<namespace>.rs` | `Input::Intermediate` 目录输出触发 `Option::unwrap()` panic | P0 |
| `MOL-PR121-08` | - [x] 将已有输出文件设为只读 `0o444`，修改 schema 后调用 `Compiler::output_dir()` | 返回包含 `E_OUTPUT` 的错误，原只读文件内容与权限保持完好且目录无残留临时文件 | 绕过只读保护强行覆盖只读文件或泄漏临时文件 | P1 |
<!-- TEST-CASES-END -->

## 测试树

<!-- TEST-TREE-BEGIN -->
- `Compiler::output_dir` 原子替换与元数据保护
  - 相同内容 no-op（保留 inode 与 mtime）：MOL-PR121-01 [primary] -> SPEC-01
  - 内容变更原子 rename（新 inode、零 staging 残留）：MOL-PR121-02 [primary] -> SPEC-01
  - 硬链接 `nlink > 1` 拒绝覆盖且双路径原内容完好：MOL-PR121-03 [primary] -> SPEC-02
  - Unix 权限位 `0o640` 跨替换保持：MOL-PR121-04 [primary] -> SPEC-03
  - 符号链接目标原子更新且保留 symlink 本身：MOL-PR121-05 [primary] -> SPEC-03
  - 恶意 IR `namespace` 路径穿越拦截：MOL-PR121-06 [primary] -> SPEC-04
  - 合法 `Input::Intermediate` 目录落盘无 panic：MOL-PR121-07 [primary] -> SPEC-04
  - 只读 `0o444` 输出文件拒绝覆盖且无临时文件泄漏：MOL-PR121-08 [primary] -> SPEC-02
  - 特权 Linux `security.{capability,ima,evm}` xattr 与非 Linux 平台元数据分支：[not_applicable] — 非特权 Linux 宿主不可构造，已于上游 PR `#121` `@zhangsoledad` 建议保留平台单测
<!-- TEST-TREE-END -->

## Spec

### SPEC-01：目录输出必须实现同目录原子替换与相同内容 no-op
- Condition: 通过 `Compiler::output_dir()` 写入相同或已变更的生成字节
- Expected: 字节相同时不重写文件（inode/mtime 不变）；字节不同时通过同目录临时文件原子 rename 替换且不遗留临时文件
- Observable: POSIX `stat` (`ino`, `mtime`) 与输出目录 `read_dir` 文件列表
- Basis: `nervosnetwork/molecule#121`
- Source: explicit
- Testing: required

### SPEC-02：拒绝覆写多硬链接或只读输出文件且失败时零副作用
- Condition: 目标文件 `nlink > 1` 或权限为只读（`0o444`）且内容需要变更
- Expected: 返回 `E_OUTPUT` 错误，原文件（及兄弟硬链接）内容与权限保持不变，输出目录零临时文件残留
- Observable: `Compiler::run()` 返回 `Err`，文件内容、`mode` 与目录条目核查
- Basis: `nervosnetwork/molecule#121`
- Source: explicit
- Testing: required

### SPEC-03：原子替换必须保留原有文件权限与符号链接结构
- Condition: 目标为自定义模式（`0o640`）文件或指向外部目标的 symlink
- Expected: 替换后权限位精确不变；symlink 本身保持为 symlink 且其指向目标内容更新
- Observable: `symlink_metadata`、`metadata().mode()` 与目标文件内容
- Basis: `nervosnetwork/molecule#121`
- Source: explicit
- Testing: required

### SPEC-04：`Input::Intermediate` 必须安全使用经校验的 `namespace` 落盘
- Condition: `Input::Intermediate` 搭配 `Output::Directory`，分别输入合法与含 `../` 的 `namespace`
- Expected: 合法 `namespace` 无 panic 落盘 `<namespace>.<ext>`；非法路径穿越返回 `E_OUTPUT` 且父目录零写入
- Observable: `Compiler::run()` 返回值与目标/父目录文件存在性
- Basis: `nervosnetwork/molecule#121`
- Source: explicit
- Testing: required

## 验证设计

- 独立预期：全部断言直接观测 POSIX 文件系统元数据（`ino`、`mtime`、`nlink`、`mode`、`is_symlink`）及磁盘字节，并经 `master`（RED）vs `pr-121`（GREEN）对照证明确实命中修复点。
- 实际入口与观察：调用公开 `molecule_codegen::Compiler::run()`，不访问任何私有函数。
- 证明边界：覆盖 Linux POSIX 文件系统完整语义；特权 xattr 与 macOS/BSD/Windows 平台分支由上游平台单测覆盖。
