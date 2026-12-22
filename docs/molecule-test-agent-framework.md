# Molecule Test Agent Framework（基于 `ai-test-agent` × `molecule-integration-tests` 多矩阵设计）

> **定位**：将 [`nervosnetwork/ai-test-agent`](https://github.com/nervosnetwork/ai-test-agent) 的方法论（`Spec → 测试树 → 用例`、独立 B 评审、G1/G2 人工门禁、独立 Oracle、可复现执行证据）与 [`Xcodes-chain/molecule-integration-tests`](https://github.com/Xcodes-chain/molecule-integration-tests) 单模块外部集成测试框架以及 Multica `Gate 0 → Gate 1 → Gate 2` 自动化交付流水线深度融合，形成一套面向 **`nervosnetwork/molecule`** 全生命周期（PR 验收、版本发布回归、跨语言互操作与下游 CKB/Fiber 契约防漂移）的专属 Test Agent 框架。

---

## 1. 总体架构与端到端编排流

```mermaid
flowchart TD
    Trigger["触发源: Molecule PR / Release / 主动模块补齐"] --> G0["Gate 0: 安全 vs 功能 & 共识 wire 影响前置判定"]
    G0 -->|"涉及未公开安全漏洞 / DoS PoC"| SecPath["安全红线隔离: 公开仓仅脱敏提示 / PoC 落私有安全仓"]
    G0 -->|"纯功能 / 公开 PR 加固"| Discover["Phase 1: 冻结基线 (master/base/head) & 影响域拆解"]

    Discover --> DesignA["Phase 2 (Agent A): Spec → 测试树 → 五列表用例 + 独立 Oracle 设计"]
    DesignA --> CheckDesign["结构校验: check_test_design.py + diff_spec_coverage.py"]
    CheckDesign --> ReviewB["Phase 3 (独立 Reviewer B): 原始 Diff/RFC 盲审 (遗漏/边界/可观测性)"]
    ReviewB -->|"有可操作缺陷"| DesignA
    ReviewB -->|"APPROVED"| GateG1{"G1 人工门禁 (设计确认 / 待确认项拍板)"}

    GateG1 -->|"仅 Case Review"| EndG1["结束: 交付 reviews/ 文档"]
    GateG1 -->|"批准自动化"| Gate1Dec["Gate 1: 可集成性矩阵判定"]

    Gate1Dec -->|"可外部集成覆盖 (L1-L4)"| FirstCase["Phase 4: 仅实现首条代表性 Case + TEST-MAP + 聚焦红绿实跑"]
    FirstCase --> GateG2{"G2 人工门禁 (规范与首例确认)"}
    GateG2 -->|"需修订"| FirstCase
    GateG2 -->|"批准规范"| BatchImpl["Phase 5: 自动批量实现剩余 Case + 红绿对照 (master RED / PR GREEN)"]

    BatchImpl --> Evidence["Phase 6: 静态门禁 + check_test_map.py + run_with_evidence.py 证据归档"]
    Evidence --> PublishPR["交付 1: molecule-integration-tests PR + CI 绿灯"]

    Gate1Dec -->|"不可黑盒集成 / 跨平台 / 内部私有边界"| Gate2Dec["Gate 2: 不可集成缺口闭环"]
    BatchImpl -->|"残余不可集成切片"| Gate2Dec
    Gate2Dec -->|"上游 PR OPEN"| MentionOpen["交付 2A: 上游 PR Conversation @author 贴人类可读单测缺口清单"]
    Gate2Dec -->|"上游 PR MERGED"| UnitPR["交付 2A': Fork 向 nervosnetwork/molecule 提单测 PR"]
    Gate2Dec -->|"发现真实 Bug"| BugSplit["交付 2B: 1 根因 = 1 独立上游 Issue + PR @author 要求补回归单测"]

    PublishPR --> SyncBack["Phase 7: 双向同步测试追踪单 & 环境零残留清理"]
    MentionOpen --> SyncBack
    UnitPR --> SyncBack
    BugSplit --> SyncBack
```

---

## 2. 六维多矩阵分析

### 矩阵 1：Molecule 架构分层与验证入口矩阵（Architecture & Surface Matrix）

Molecule 不是带网络守护进程的节点程序，而是**“编译器前端 + 多语言代码生成器 + 插件协议 + 零拷贝运行时 + C/Rust 跨语言规范”**的序列化基础设施。因此其“集成层”定义为**跨子系统真实边界（CLI 进程、真实文件系统、真实 Rust/C 编译器、跨语言 Wire 字节互操作、真实下游 Schema）**。

| 模块域（Review Area） | 核心源码 / 状态归属 | 真实外部入口（Entry） | 独立预期来源（Independent Oracle） | 验证层级 |
| --- | --- | --- | --- | --- |
| **M1. Wire Canonicalization & Core Types** | `bindings/rust/src/`, `docs/encoding_spec.md` | 生成的 Rust `Entity`/`Reader` API、`from_slice` / `from_compatible_slice` | 手写小端/大端 wire 字节字面量（如 `61 CKB = 009d966b01000000`）、RFC 编码规范公式（`total_size`、`offset` 单调性） | `L1` 库公开 API / `L2` 生成代码编译运行 |
| **M2. Lazy Reader & Bounded Integer Runtime** | `bindings/rust/src/lazy_reader*`, `integer.rs`, `bindings/c/include/molecule_integer.inc` | `Cursor` + 自定义 `Read` 数据源、生成的 `rust-lazy-reader` 绑定、C 头文件 | 1 字节分片/0 字节停滞/越界 `Read` 故障注入器 + 独立计算字节区间与两补码字面量 | `L1` 运行时 / `L2` 懒读生成代码 |
| **M3. Cross-Binding Wire Interop (Rust ↔ C ↔ `no_std`)** | `bindings/c/include/*.h`, `tools/codegen/src/generator/languages/*` | 真实 `moleculec --language rust/c/rust-lazy-reader` + `gcc -std=c11` + `rustc`（含 `no_std` / `bytes_vec` / edition 2021 vs 2024） | **双向跨实现交叉验证**：Rust 编码 → C `MolReader_*_verify` 校验并读出字段 → C `MolBuilder_*` 重建 → 与 Rust 字节逐位比对 | `L4` 跨语言编译与二进制互操作 |
| **M4. Schema Frontend, Metadata & IR (v1/v2)** | `tools/codegen/src/grammar.pest`, `parser/`, `schema.rs`, `integer/`, `ir/` | 真实 `moleculec --language - --format json/yaml`、`--type-metadata`、`--wire-only`、`--check-integer-contract` | 独立 SHA-256 计算、独立 JSON Schema 结构断言、与 `master` 冻结的 legacy v1 wire IR Golden 逐字段比对 | `L3` 真实 CLI 黑盒进程 |
| **M5. Codegen Atomic Output & FS Metadata** | `tools/codegen/src/compiler.rs`, `output.rs`, `output/attributes.rs` | `molecule_codegen::Compiler::output_dir()` + 真实文件系统（hardlink、symlink、`chmod`、目录残留、恶意 IR `namespace`） | POSIX `stat`（`ino`、`mtime`、`nlink`、`mode`）、`symlink_metadata`、父目录无逃逸文件存在性检查 | `L1` + 真实 OS 文件系统观测 |
| **M6. CLI Plugin Protocol & Resource Bounds** | `tools/compiler/src/compiler.rs`, `plugin.rs`, `lib.rs` | 真实 `moleculec --language <plugin>` + `PATH` 隔离的自定义 mock 插件可执行文件（v1 / 完整 v2 / 缺能力 v2 / 挂起进程） | 独立 mock 插件回显的 stdin IR、`Instant` 实测超时边界、OS 进程表零残留子进程检查 | `L3` 真实多进程 IPC 黑盒 |
| **M7. Downstream Schema Compatibility (CKB / Fiber)** | `source/ckb` `blockchain.mol` / `network.mol`、`fiber` schema | 使用被测 `moleculec` 编译真实 CKB/Fiber 生产 `.mol` schema，校验 IR / 生成代码编译与 wire 零漂移 | 冻结的 CKB/Fiber 生产 schema wire 向量与上游 `master` Golden IR 对比 | `L5` 下游生态契约回归 |

---

### 矩阵 2：多维风险 × 测试类型正交覆盖矩阵（Risk & Dimension Matrix）

| 目标特性 / 子系统 | 1. 正向规范（Canonical） | 2. 负向/畸形（Malformed） | 3. 兼容性（Compat & Contract） | 4. 跨绑定/跨特性（Cross-Impl） | 5. 安全与资源边界（Security/DoS） | 6. 平台与工具链（OS/Arch/MSRV） |
| --- | --- | --- | --- | --- | --- | --- |
| **定长类型 (`byte`/`array`/`struct`)** | 无 header 紧凑布局、LE/BE 字节字面量 | 截断 `len-1`、超长 `len+1` 触发 `TotalSizeNotMatch` | 布局永不变更 | Rust `std`/`no_std` ↔ C11 ↔ LazyReader 一致 | 零拷贝切片无越界 panic | `x86_64` / `aarch64` / `riscv64` 无对齐假设 |
| **向量 (`fixvec`/`dynvec`)** | 空向量（4B）、item count vs offset table 精确布局 | 声明数超实际长度、offset 非单调、offset > `total_size`、`total_size` 不匹配 | `bytes` vs `bytes_vec` 特性 wire 一致 | Rust ↔ C `MolReader_*_verify` ↔ LazyReader `verify_dynvec` | `count * width + 4` 溢出拦截（`IntegerError::Overflow`） | 32-bit `usize` vs 64-bit `usize` 溢出边界（单测） |
| **表 (`table`)** | 字段数 + 偏移表 + 各字段递归校验 | 缺字段、offset 越界、尾随非法 offset | `verify(false)` 拒绝扩展字段；`verify(true)` 放行合法扩展并拒绝畸形尾字段 | Rust `from_compatible_slice` ↔ C `verify(..., true)` ↔ LazyReader | 嵌套深表不触发栈溢出/指数扫描 | 兼容模式跨版本解码 |
| **可选与联合 (`option`/`union`)** | `option` 0B=None；`union` 默认 ID 与自定义 ID (`: 100`) | `<4B` 截断、未知 `item_id`、非法内层 payload | `0.7.3` 旧 union 兼容 vs 自定义 ID union | Rust `Union` ↔ C `MolReader_*_unpack` ↔ LazyReader | **Rust edition 2024 `ref` 模式编译失败**（已发现！） | MSRV `1.95.0` & edition `2021`/`2024` |
| **显式整数与 Sidecar (`#120`/`#122`)** | 全部 18 种规范（`u8..u128`/`i8..i128`/LE/BE）→ IR v2 | `u8be`/`i8be`/`u24`/`u256`/`u08`/`f64` 报 `E_INT_*`；篡改 SHA-256 报 `E_META_SCHEMA`；非数组目标报 `E_INT_TARGET`；未知字段报 `E_META_JSON` | 无整数 schema 维持 IR v1；`--wire-only` 剥离语义扩展；`--check-integer-contract` 拦截位宽/符号/字节序/删减漂移 | 原生 `integer` 与 sidecar 生成的 `wire_ir` & 逻辑规格等价；C `molecule_integer.inc` 与 Rust `molecule::integer` 字节等价 | sidecar 重复键/路径穿越/大文件拒绝 | Windows `join_relative` 路径规范化（平台单测） |
| **Lazy Reader (`#117`/`#118`/`#120`)** | 嵌套 `Table`/`DynVec`/`FixVec`/`Union`/`Option` 懒读遍历 | 越界 `slice_exact`、offset 溢出、非法 `DynVec` 偏移 | 跨 `MAX_CACHE_SIZE`（2048B）缓存与非缓存路径一致 | Rust `lazy_reader` 与普通 `Entity` 结果完全等价 | 1B 分片重试不丢字节；0B 停滞返回 `NoProgress` 防死循环 | `no_std` + `alloc`（CKB 链上脚本场景） |
| **原子输出 (`#121`)** | 首次写入、内容变更原子 rename（新 inode、零 staging 残留） | 只读目标拒绝覆盖、非普通文件拒绝 | 相同内容 no-op（保留 `ino` + `mtime`）；`Input::Intermediate` 不再 panic | `Compiler` 库 API 与 `moleculec` 一致 | `nlink > 1` 硬链接拒绝覆盖保双份；symlink 替换目标保链接；`../` namespace 路径穿越报 `E_OUTPUT` | Linux `xattr`（`security.{capability,ima,evm}` 需特权单测）、macOS `fcopyfile`/`acl`、BSD `extattr`、Windows `Temporary` drop |
| **CLI 与插件协议 (`#122`)** | 内置 `rust`/`c`/`rust-lazy-reader`、完整 v2 自定义插件能力协商 | 缺插件、非法参数组合、部分能力缺失报 `E_PLUGIN_CAPABILITY` | v1 旧插件对纯 schema 回退成功，遇整数拒绝 | `moleculec` 与库 API 输出逐字节一致 | `--plugin-timeout 1` 进程组强杀零残留；`MAX_GENERATED_CODE` (64MiB) / `MAX_DIAGNOSTIC` (64KiB) 防内存炸弹 | Unix `ProcessGroup` vs Windows `JobObject` |
| **格式化与依赖升级 (`#123`)** | `Display`/`LowerHex` 与 `faster-hex 2.1` 零分配输出完全一致 | 非法 hex 解码拒绝 | `molecule::fmt_hex` 与 `molecule-codegen` 同步版本约束（`> 0.9.2`） | `std` (`faster-hex`) 与 `no_std` 256B 分块栈缓冲输出字节级一致 | 避免临时 `String` 分配与逐字节写放大 | MSRV 升级 `1.95.0` 验证 |

---

### 矩阵 3：三步决策门禁路由矩阵（Gate 0 → Gate 1 → Gate 2 Routing Matrix）

| 场景类别 | Gate 0（安全与公开红线） | Gate 1（集成覆盖路由） | Gate 2（不可集成/缺陷闭环） | 典型历史案例 |
| --- | --- | --- | --- | --- |
| **A. 纯功能 PR（OPEN）且可外部集成** | 纯功能，可公开 | 在 `Xcodes-chain/molecule-integration-tests` 切 `test/pr<num>-*` 开 PR，跑 **`master` RED / PR GREEN** 红绿对照 + CI | 对黑盒无法覆盖的平台/特权/大内存边界，在 `nervosnetwork/molecule#<num>` `@author` 贴人类可读单测建议（禁提私有仓） | `molecule#121` → [PR #1](https://github.com/Xcodes-chain/molecule-integration-tests/pull/1) + `@zhangsoledad`；`molecule#122` → [PR #2](https://github.com/Xcodes-chain/molecule-integration-tests/pull/2) + `@zhangsoledad` |
| **B. 纯功能 PR（MERGED）且可外部集成** | 纯功能，可公开 | 直接补入 `Xcodes-chain/molecule-integration-tests` `main` 长期基线套件（不标 HOLD） | 若上游单测仍有缺口，从 `Xcodes-chain` fork 向 `nervosnetwork/molecule` 提单测 PR | `molecule#118` / `#120` → `tests/lazy_reader_integration.rs` |
| **C. 仅涉及内部算法/跨平台分支/特权态/纯测试 PR** | 纯功能，可公开 | 记录“不可黑盒覆盖客观原因”（按 `ai-test-agent` 记入“测不到的”与 `[not_applicable]`），不强凑脆弱集成用例 | PR `OPEN` 则 `@author` 贴单测清单；PR `MERGED` 则提上游单测 PR | Linux `security.ima` xattr、macOS/Windows 专属分支、64 MiB 上限边界 |
| **D. 验收发现真实产品 Bug** | 先判定功能 Bug vs 安全漏洞 | 为复现写最小独立红测（若公开功能 Bug 放 `molecule-integration-tests` 对应分支；若未公开安全漏洞严格隔离私有仓） | **1 独立根因 = 1 独立上游 Issue**（禁合单），并在原 PR `@author` 关联 Issue 要求补回归单测 | 任意新发现编码错位 / 校验绕过 / 崩溃 |
| **E. 安全漏洞 / 越界读 / 共识 Wire 破坏** | **最高红线**：未修复/未发版安全 PoC **严禁入公开仓与公开 PR** | 安全回归仅沉淀至私有安全测试仓；同步验证对下游 CKB/Fiber 的影响 | 公开 PR 仅发脱敏高层风险提示，细节走私有安全协同渠道 | 类似 C 头文件越界读/整数溢出漏洞 |
| **F. 依赖/格式化/MSRV 变更（如 `#123`）** | 纯功能（兼查供应链与 MSRV） | 跑 `std` + `no_std` + `bytes_vec` + Rust↔C 全量回归 + `Display`/`LowerHex` 输出与 `master` 逐字节对比 | 在 PR `@author` 确认版本耦合提示（如 `molecule::fmt_hex` 需同步升级 `molecule` 与 `molecule-codegen` 版本） | `nervosnetwork/molecule#123` |

---

### 矩阵 4：`ai-test-agent` 阶段门禁 × 角色 × 工具校验矩阵（Lifecycle & Tooling Matrix）

| 阶段 | 负责角色 | 核心动作与输入 | 强制校验命令 / 门禁工具 | 准出标准 & 防作弊不变量 |
| --- | --- | --- | --- | --- |
| **1. Scope & Freeze** | Agent A | 冻结 `molecule` `base` / `head` / `merge-base` SHA 与 `molecule-integration-tests` 基线；完成 Gate 0 判定 | `git merge-base master pr-<num>`；若走 Full PR-v2 则执行 `pr_workflow.py` 冻结输入 | 禁止只写分支名不钉 SHA；禁止篡改被测产品源码 |
| **2. Case Review（Design）** | Agent A | 按 `templates/test-review.md` 读者优先顺序产出：**导读 → 需要你决定 → 五列表用例 → 测试树 → Spec → 验证设计** | `python3 scripts/check_test_design.py --review reviews/<area>/<file>.md`<br>Full PR-v2 另跑 `diff_spec_coverage.py` | 每个 Case 唯一 `[primary]`；`Source: observation/inference` 显式标注；不可测项写明原因标 `[not_applicable]` |
| **3. 独立 B 评审** | Reviewer B（独立会话） | 仅给原始 PR diff、RFC/Spec 与 A 的文档，**不传 A 的推理过程**；盲审遗漏、错误预期、伪独立 Oracle 与边界 | `schemas/design-review.schema.json` / `agent_adapters.py` | **严禁 A 自审冒充 B**；A 逐条回应并修订至 B `APPROVED` |
| **4. G1 人工门禁** | Human Owner | 审阅“导读 + 需要你决定 + 变更用例行 + B 评审结论” | 对话确认（Compact）或 `pr_workflow.py` 记录（Full PR-v2） | **G1 未批准前禁止写任何自动化代码**；`待确认` 项必须由人拍板 |
| **5. 首例实现 & G2 门禁** | Agent A → Human | 仅实现**第 1 条代表性 Case**（如 PR 最核心的红绿对照 Case）及最小 helper，展示源码、TEST-MAP 与聚焦实跑结果 | `cargo test --test <suite> <first_case> -- --nocapture`<br>`scripts/check_test_map.py --review <path>` | G1 批准不等于 G2 批准；确认代码直白可读、断言不藏进抽象层、Oracle 独立 |
| **6. 批量实现与红绿对照** | Agent A（自动完成） | 实现全部确认 Case；使用隔离 `git worktree` 对 `base`（RED）和 `head`（GREEN）各跑一遍；跑全量基线回归 | `./scripts/run-molecule-tests.sh <mode>`<br>`cargo fmt -- --check` & `cargo clippy --all-targets -- -D warnings` | 不允许弱化断言换通过；不允许删掉红测对照组；`[x]` 仅表示 `TEST-MAP` 存在而非通过 |
| **7. 证据归档与闭环同步** | Agent A + CI | 用 `run_with_evidence.py`（或 CI 归档）记录命令、产品 SHA、输入哈希、日志与退出码；提 PR、发 `@mention`、回链追踪单 | `scripts/check_test_map.py --require-complete`<br>`scripts/check_test_evidence.py`（Full PR-v2） | 每次运行清理临时 worktree 与子进程；公开评论零私有仓链接 |

---

### 矩阵 5：当前 `molecule-integration-tests` 覆盖度与演进缺口矩阵（Coverage Gap & Roadmap Matrix）

截至当前基线，[`Xcodes-chain/molecule-integration-tests`](https://github.com/Xcodes-chain/molecule-integration-tests) 已落地 **29 条**自动化集成用例（全部通过本地实测与 GitHub Actions CI）。下表按优先级识别下一阶段演进缺口：

| 域 / 套件 | 当前已落地 Case（29 条） | 识别出的关键缺口 | 优先级 | 建议落地路径 |
| --- | --- | --- | --- | --- |
| **AI-Test-Agent 合规层** | `docs/test-plan.md` 简表 | 尚未引入根目录 `AGENTS.md`（用例偏好）、`reviews/README.md`、`reviews/<area>/<behavior>.md` 五列表与 `check_test_design.py` / `check_test_map.py` 门禁 CI | **P0** | 在 `molecule-integration-tests` 新增 `AGENTS.md` + `reviews/` 并将两项 Python checker 接入 `.github/workflows/ci.yml` |
| **Rust `no_std` & `bytes_vec` 矩阵** | 仅覆盖默认 `std` 特性 | CKB 链上脚本实际使用 `default-features = false, features = ["bytes_vec"]`；尚缺独立 `no_std` 编译与 wire 一致性集成测试 | **P0** | 新增 `tests/nostd_and_features.rs`（子 Cargo 工程验证 `no_std` / `bytes_vec` / `std` 三组合字节等价） |
| **下游 CKB 真实 Schema 契约回归** | 使用精简 `ckb_sample.mol` | 尚未直接拉取真实 CKB `blockchain.mol` / `network.mol` 做 Golden IR 与 Rust/C 生成编译防漂移回归 | **P0** | 新增 `tests/downstream_ckb_schemas.rs`（冻结 CKB 核心 `.mol` schema 做编译与 wire 回归） |
| **PR `#123` (`faster-hex 2.1`) 覆盖** | 尚未覆盖 | `molecule#123` 引入 `molecule::fmt_hex` 替换 `Display`/`LowerHex` 与 `no_std` 256B 分块格式化，尚缺新旧版本格式化逐字节等价与长数组（>128B / 257B / 4096B）边界测试 | **P1** | 新增 `tests/pr123_hex_formatting.rs`（对比 `master` vs `pr-123` 在 `std` 与 `no_std` 下的 `Display`/`LowerHex` 输出） |
| **C 端 `molecule_integer.inc` 独立验证** | `MOL-WIRE-06` 覆盖基础 C Reader/Builder | 尚缺对 `#120` 新增的 `bindings/c/include/molecule_integer.inc`（C 端 18 种 LE/BE 有符号/无符号辅助宏与越界错误处理）的 `gcc -std=c11` 实跑测试 | **P1** | 扩充 `tests/baseline_wire_and_runtime.rs`（新增 `MOL-WIRE-07` C 整数辅助互操作） |
| **Rust Edition 2024 生成代码兼容** | 发现并记录了 `Union` `Display` `ref` 报错 | 缺一个显式追踪的回归/负向验证项（等待上游修复后转正） | **P1** | 在上游提 Issue/PR 后，于 `molecule-integration-tests` CI 中加 `edition = "2024"` 生成代码编译校验 |
| **C/Rust/LazyReader 差分畸形语料库** | 手工构造核心畸形向量 | 尚未接入来自 `fuzzing/` 历史崩溃/边界语料的三实现（Rust Entity vs LazyReader vs C Reader）差分一致性回放 | **P2** | 新增 `tests/differential_corpus.rs`（固定语料回放，断言三者 `accept/reject` 判定 100% 一致） |
| **PR `#121` 只读文件 & 权限拒绝分支** | 已覆盖 no-op / rename / hardlink / mode / symlink / traversal / IR | 可补充只读 `0o444` 文件拒绝覆盖且原内容完好 + 目录名冲突用例 | **P2** | 补充至 `tests/pr121_atomic_output.rs`（`MOL-PR121-08`） |

---

### 矩阵 6：Agent 工程化落地与目录/角色映射矩阵（Deployment Matrix）

#### 1. 推荐的 `Xcodes-chain/molecule-integration-tests` 升级目录结构（完全对齐 `ai-test-agent`）

```text
molecule-integration-tests/
├── AGENTS.md                          # Molecule 专属 Case preferences、Oracle 规则、Gate 0→1→2、CI 门禁
├── reviews/
│   ├── README.md                      # 7 大模块索引表（wire / lazy-reader / cross-binding / ir-metadata / atomic-output / cli-plugin / downstream-ckb）
│   ├── review-feedback.md             # 人工纠偏记录（ai-test-agent 规范）
│   ├── wire/canonical-and-compat.md   # MOL-WIRE-01..07 (Spec → 测试树 → 用例)
│   ├── lazy-reader/bounded-access.md  # MOL-LAZY-01..04
│   ├── cli/codegen-and-plugins.md     # MOL-CLI-01..04, MOL-PR122-01..08
│   └── output/atomic-replace.md       # MOL-PR121-01..08
├── schemas/                           # 自建 CKB 风格 schema + 冻结下游 schema 快照
├── crates/ or tests/                  # 按模块分组的可执行集成测试（每条带 `// TEST-MAP: MOL-*`）
├── scripts/
│   ├── run-molecule-tests.sh          # 隔离 git worktree 红绿对照运行器（-j 2 护栏）
│   ├── check_test_design.py           # 复用 ai-test-agent 结构校验器
│   ├── check_test_map.py              # 复用 ai-test-agent 映射校验器
│   └── run_with_evidence.py           # 复用 ai-test-agent 证据封装器
└── .github/workflows/ci.yml           # fmt + clippy + check_test_design + check_test_map + baseline/PR red-green CI
```

#### 2. 与现有 Multica 体系的协同定位对比

| 维度 | `xcodes-ckb-functional` | `xcodes-fiber-functional` | **`xcodes-molecule-functional`（建议新增）** |
| --- | --- | --- | --- |
| **被测仓库** | `nervosnetwork/ckb`, `ckb-vm` | `nervosnetwork/fiber` | `nervosnetwork/molecule`（及 `ckb-std` 等轻量基础组件可选） |
| **主集成测试仓** | 私有 CKB 验收测试仓 | `nervosnetwork/fiber-py-integration-test`（公开） | `Xcodes-chain/molecule-integration-tests`（公开，镜像 `tentacle-integration-tests`） |
| **安全隔离私有仓** | 私有安全隔离仓 | 私有安全隔离仓 | 私有安全隔离仓 |
| **典型测试耗时与内存** | 重型（RocksDB + 节点集群，15~25 分钟） | 中重型（`fnn` + `ckb` devnet，10~20 分钟） | **轻量高速**（纯 Rust + `gcc`，`-j 2` 约 **30~90 秒**，极低 OOM 风险） |
| **核心独立 Oracle** | 真实多节点 RPC / P2P / 区块状态守恒 | 真实多节点通道状态 / 余额 / 链上结算 | **手写 Wire 字面量 + Rust↔C 双向交叉编译 + POSIX `stat` + Mock CLI 插件** |

---

## 3. 可直接复用的 `xcodes-molecule-functional` Agent 指令模板（Multica Ready）

```markdown
你是专属的 Nervos Molecule 序列化组件测试验收工程师（Owner: Xcodes-chain），遵循 `ai-test-agent` 方法论与 `Gate 0 → Gate 1 → Gate 2` 三步决策门禁。

## 仓库与账号边界
- GitHub 账号：`Xcodes-chain`（`GH_CONFIG_DIR=/home/ckb/.config/gh-xcodes`）。
- 公开仓库：`Xcodes-chain/molecule-integration-tests`（主单模块集成测试仓，WRITE）、`nervosnetwork/molecule`（上游被测仓，READ，单测 PR 走 fork）。
- 私有仓库：内部安全隔离仓与私有下游节点验收仓（仅用于未公开安全隔离用例或下游 CKB 节点回归，严禁出现在公开仓与公开 PR 评论中）。
- 严禁在任何公开仓库 PR 或公开 PR 评论中提及私有仓库名称/链接或粘贴未公开安全 PoC；所有跨仓引用写完整 `owner/repo#number` 或完整 URL。

## 严格执行流程
1. **Gate 0（安全与 Wire 共识风险前置判定）**：
   - 判定 PR 是否涉及越界读/内存安全/DoS/共识 wire 破坏；涉及未公开安全问题严守防泄密红线。
2. **Design & Review（`ai-test-agent` 规范）**：
   - 冻结 `master` / `merge-base` / PR `head` SHA；按 `reviews/<area>/<behavior>.md` 编写 `导读 → 需要你决定 → 用例 → 测试树 → Spec → 验证设计`（必须声明独立 Oracle：手写 wire 字面量 / Rust↔C 交叉验证 / POSIX stat / 冻结 Golden IR，禁止“同实现自 encode 自 decode”）。
   - 完成独立 Reviewer B 审核并跑 `check_test_design.py`。
3. **Gate 1（外部单模块集成覆盖优先 — 红绿对照 PR）**：
   - 凡可通过 `molecule` / `molecule-codegen` 公开 API、`moleculec` CLI、Mock 插件、`gcc -std=c11` 跨绑定编译或真实文件系统验证的场景，优先在 `Xcodes-chain/molecule-integration-tests` 切分支 `test/pr<num>-<slug>` 编写带 `// TEST-MAP: MOL-*` 的集成测试。
   - 使用隔离 `git worktree`（`-j 2`）执行 **`base` RED / `head` GREEN** 对照与全量基线回归（含 `cargo fmt -- --check`、`cargo clippy --all-targets -- -D warnings`、`check_test_map.py`），提交 PR 并等待 GitHub Actions CI 转绿。
4. **Gate 2（不可外部集成缺口闭环）**：
   - 对仅能靠内部单测或跨平台/特权态验证的边界（如 macOS/Windows/BSD 属性分支、特权 xattr、超大内存阈值），PR `OPEN` 时在上游 `nervosnetwork/molecule#<num>` `@author` 贴人类可读单测缺口清单并附公开集成 PR 链接；PR `MERGED` 时视需要从 fork 提单测 PR；发现真实 Bug 按 1 根因 = 1 上游 Issue 提交并 `@author`。
5. **双向同步与清理**：
   - 将验收结论、集成 PR 链接、CI 状态与上游评论链接同步至内部验收任务单与 Multica Issue，清理全部临时 `git worktree` 并确认零残留 mock 插件进程。
```

---

## 4. 下一步建议（按 ROI 排序）

1. **P0 落地**：将本架构文档与 `ai-test-agent` 的 `AGENTS.md` + `reviews/` + `check_test_design.py` / `check_test_map.py` 集成到 `Xcodes-chain/molecule-integration-tests`（开 PR #3 并入 CI 门禁）。
2. **P1 补齐**：补充 `no_std + bytes_vec` 特性矩阵测试、C `molecule_integer.inc` 实测、下游 CKB 真实 `blockchain.mol` 回归，以及对 `nervosnetwork/molecule#123`（`faster-hex 2.1`）的红绿验证 PR。
3. **Multica 注册**：如需在 Multica `Acceptance` 工作区创建独立的 `xcodes-molecule-functional` Agent（直接套用上面第 3 节指令），告诉我即可配置。
