# DreamScript 全树实现审查（2026-11-29）

非规范性评审文档：基于当日 HEAD `5eaf2e9d`，接续 `docs/reviews/2026-11-27-gap-analysis-and-roadmap.md`（基线 `08f836e6`，此后 151 个提交）。本文不记录裁决。语言表面或实现边界变化后，本文结论可能失效。

## 结论

两天 151 个提交把上一份评审点名的大批日常动作缺口闭合了：别名与集合值语义、句柄构造错误化、闭包进堆位置、`sort_by`、块内 `fn`、负 float 字面量、`char` 未装箱、`ref[t]`、`box[t]`、channel deadline 与 deinit 载荷、threadpool bridge、链接期的 impl 跨包一致性。修复速度和修复质量都高，且每项带 e2e 与 pin。

本次审查的重心从「表面缺什么」转向三个更深的层面，结论也落在三处。

第一，tier 1 的结构性成本终于有了精确读数：Callgrind pin 表给出 dispatch 约 100+ Ir/uop（CPython 3.14 的自适应解释器约 20 到 60），一次 claim 型字符串字面量往返约 1207 Ir，组合子每元素 hosted 重入约 833 Ir。对照仓库自己的内核表，fib 上比 node 慢 14 倍、比 CPython 3.14 慢 2.3 倍。这不是调优问题，而是三个具体冗余叠加：运行期槽检查在加载期验证之后重复支付、KSTR 命中行每次做 O(len) 内容重验证、栈分块二级寻址。三者都有低风险的收法，合计有望拉平 CPython；3 到 10 倍 C 的章程目标仍必须等 tier 2。

第二，「checker 放行、lowering 拒绝」的分层缝隙仍然成族存在，且出现了新的形态：带值测试的 match 臂被穷尽性记作覆盖整个成员，`ds check` 放行 `foo(1)` 加 `bar` 的写法，lowering 才以 DS4009 拒绝（消息自认 the checker accepted it）。conformance 的 typecheck 关卡会放过这类程序。同类还有 `~Copyable` 的 per-span 拒绝族。

第三，出现了一个吞错类的正确性 bug：脚本顶层的 `?` 是静默 no-op，`read_file("missing")?` 后程序以 0 退出、零输出、后续语句照跑。加上仍未修的组合子 Rust 栈溢出（11-27 C3 同源）与新增的尾调用取消盲区，这三个是本轮最需要先动的。

标准库广度仍然停在「能写教程」：无正则、无路径操作、无加密哈希与 base64、无 CLI 参数解析、无日志、`http_get` 仍是 total 签名（失败即停、不可 catch）、net 面无二进制、文件句柄只读。工具链侧无 `ds publish`、调试器与 profiler 没有 CLI 门面、LSP 缺 rust-analyzer 级的半数功能。

一句话：承诺的兑现速度在加快，但性能欠账现在有了账本，分层缝隙与吞错路径比表面缺口更值得排前。

## 1. 方法与核实口径

三个 subagent 分头审查，全部只读，仓库零改动。前端（ds-parse、ds-check、ds-diag、ds-fmt），后端（ds-lower、ds-vm、ds-abi、ds-rt、ds-pins），生态（ds-stdlib、ds-cli、ds-pkg、ds-lsp、ds-ffi、ds-mod、ds-query）。探针运行在预构建的 `target/debug/ds`（2026-11-29 构建，与 HEAD 同步）。每条缺口注明核实方式：已复现表示探针跑出了相同结果（评审者对其中六条做了二次复核），代码核对表示读过 HEAD 的对应分支，未验证表示只有 subagent 的报告。

测试基线全部通过（`flock -s`，`-j 4`）：ds-parse/diag/fmt 351/351，ds-check 537/537，ds-pkg/ds-ffi/ds-lsp/ds-mod/ds-query 全绿，ds-cli examples 集成 27/27。未运行 benchmark；wall-clock 对比沿用仓库提交的 `benchmarks/results/2026-11-21-kernels.jsonl`（单样本，仍未刷新），标准库算法的耗时数字是同一 debug 二进制内 `mono()` 对照原生基线的实测。

## 2. 基线变化

11-27 评审的结论追踪。只列有结论可下的条目，核实方式同上。

| 基线结论 | 现状 | 证据 |
|---|---|---|
| C1 集合就地写入对 `const` 别名可见 | 已解决 | 值语义 2026-11-27 落地（item 170），copy-before-write 有 pin（mutation kernel +13.6% 指令税，计数读的静态消解仍是欠账，见 5.1） |
| C2 七个 total 入口失败即停 | 已解决 | 句柄构造改答 `handle \| err`（2026-11-28），`timeout(net_connect(...))` 可组合 |
| C3 经组合子的递归走 Rust 栈，深时 abort | 仍成立 | `crates/ds-vm/src/vm/host.rs:91` 的 `call_hosted_in` 仍无栈余量护栏，见 4.1 |
| C4 嵌套 case 子模式过检查后在运行期错位 | 已解决（原形态） | 检查期拒绝；但穷尽性出现新的缝隙形态，见 4.1 |
| C5 `ds run` 末尾多打一行 `0` | 已解决 | 已复现：unit 答案不再回显 |
| C6 语句位置丢弃 `() \| io_err` 无诊断 | 恶化为顶层 `?` 静默 no-op | 已复现，见 4.1，比「无诊断」更糟：错被吞掉且以 0 退出 |
| C7 trap 回溯无帧数上限 | 未验证 | 本轮未复查 |
| C8 检查期接受的代码在 lowering 被拒 | 仍成立 | 新实证一条（4.2），`~Copyable` 的 per-span 拒绝族同属 |
| C9 诊断提示指向被拒或过期写法 | 大体改善，残留两条 | `"a" + 1` 引用 B7 而非 B8 且无建议；`flow.rs:263` 的 "the stdlib traits arrive at M3" 过期文案仍在 |
| C10 SIGINT 切不断纯计算 | 同族仍成立 | 取消观察点不覆盖 CALLT 转移，nursery cancel 切不掉尾递归 child，见 4.1 |
| C11 引用环永久泄漏 | 仍成立 | two-hook collector 仍只有 H4 一句话；`x.push(x)` 合法且无诊断 |
| E1 负 float 写不出来 | 已解决 | 已复现：`const x = -3.5` 通过 |
| E2 int 与 float 无转换函数 | 仍成立 | 已复现：`float(2)` 报 DS2002（type called as a function），reference.md 全表无转换拼写 |
| E3 可调用值进不了集合/字段 | 已解决 | 闭包进堆位置 2026-11-27 落地，`f()()` 与 fn 字段点调用同轮 |
| E6 只有 `derive(ord)` 一种排序 | 已解决 | `sort_by` 与 ord 路由的 `sort` 均落地 |
| E8 @std 自由函数名占扁平命名空间 | 仍成立 | 已复现：用户 `fn max(a: int, b: int)` 报 DS2005 指向 ambient |
| E9 没有局部函数 | 已解决 | 块内 `fn` 2026-11-27 落地（item 155） |
| X1 对照表过期且无 C 基线 | 仍成立 | 表仍是 2026-11-21 的单样本，151 个提交未刷新 |
| X2 槽值逐槽带标签 | 仍成立 | `Value` 现为 8 字节 tag 加 8 字节 payload 的 16 字节枚举（`crates/ds-vm/src/value.rs:44`），比基线评审时更宽 |
| X3 标准库组合子二次复杂度 | 仍成立 | `zip` 5000×5000 实测 38.5s、`enumerate` 20k 实测 6.2s，见 5.3 |
| S2 `println(42)` 报错 | 仍成立 | 已复现：DS2001 "argument has type int, not contained in string" |
| T4 调试器与 profiler 只有 VM API | 仍成立 | `ds` 的子命令表仍无入口 |

模式总结：凡是「一个 S 级的表面缺口」，两天内基本被清掉；凡是「结构性成本」或「跨层组合缝隙」，一条都没动。

## 3. 与成熟语言相比的局限

### 3.1 性能载体（对 LuaJIT、CPython 3.14、JVM、Go）

dispatch 是单个约 2950 行、约 60 臂的 `match byte`（`crates/ds-vm/src/vm/execute.rs:29`），无 threaded dispatch。BL-3 承诺的 computed goto 或尾调用线程化，stable Rust 可用的 fn 指针表路线没有做。每个臂重复支付 operand 解包、`Result` 包装与槽位检查。每条 uop 约 3 次槽访问，每次槽访问都做越界检查加判别式比对，而这些在加载期的 body validation 里已经验证过一遍。栈是 256 词分块的 `Box<[Word; 256]>`，`Index` 两级寻址（`crates/ds-vm/src/vm/fiber.rs:292`），每条 uop 的槽访问全部付双跳；分块带来的地址稳定性没有生产消费者。`Value` 16 字节，`list[int]` 的运行时表示是 `Vec<Value>`（每元素 16 字节而非 8 字节裸 i64），数值密集负载的内存带宽直接翻倍。

RC 无环收集：`list` 自含（`x.push(x)`）即永久泄漏，Perceus 论文本身依赖周期回收兜底，H4 的 two-hook collector 是 growth path 但未实现。字符串每对象带 RcHeader 加 Box 加惰性 char 表加 hash 缓存，concat 全量分配，无 rope（backlog 已列）。并发侧执行器单线程（裁决 0.x），`par_map` 已从用户面退休（item 163），fork pool 只放行纯标量入口且默认关；非 Linux 宿主 reactor 缺 kqueue/IOCP，落 blocking twin 或 threadpool bridge（`--threadpool-bridge` 已接进 CLI，默认关）。tier 2 的 copy-and-patch（M8）未启动，全部章程性能承诺压在 tier 1 上。

正面：拆箱承诺完整兑现（标量裸放槽内、union 裸 tag 加 payload、`char` 是槽内码点），TCO 实测成立（CALLT 保 fp 加 slide，`max_stack_len` 恒定为验收标准），内联缓存齐备且正确性不依赖缓存，启动延迟（冷 18.7ms、暖 4.1ms）对脚本语言优秀。

### 3.2 类型与表达力（对 Rust、TS、Swift、Kotlin）

推断是纯双向：lambda 参数没有期望类型即 DS2002，`const f = x => x` 不可写；顶层强制边界签名；泛型函数值与高阶统一被 B2 永久排除。脚本即席性弱于 TS，靠边界签名纪律补偿。闭包捕获 `var` 即移动（F2，2026-11-25 item 118）：两个 lambda 不能引用同一个 `var`，计数器/累加器回调、事件处理器注册这类最常见模式只能绕道 `chan[t]` 或显式状态对象。

模式匹配无范围模式（`0..=9` 不存在），`@` binder 被排除，guard 不能以裸标识符结尾——`a if ready => ...` 落到无信息的 DS1001（DS1016 设计上不覆盖 one-name guard），失败消息完全无法指引修复。模块内 enum case label 全局唯一（F9.5）：两个第三方库各声明一个 `not_found` case 就撞死在 DS2005，且错误不提示 `type::label` 逃生门。括号深度硬上限 40 层（`lexscan.rs:38`），机器生成的深嵌套配置可能撞上，无逃生门。

解析器无错误恢复：语法错误一轮只报一个（pest 单发映射），无残缺 AST，LSP 修一错看一错。缓解：词法预扫描（未闭合字符串、括号错配、散分号）是多条并带建议的。增量编译是包粒度：块粒度接缝 `BlockSource` 已实现但 resolve/check 无消费者，多文件库包的 LSP 延迟随包规模线性涨。

### 3.3 标准库广度（对 Python、Node）

@std 加 ambient 公开面共约 158 个顶层条目，ds 源码约 1800 行。完全缺失：正则、路径操作（join/basename/extension/normalize，跨平台路径完全裸露）、加密哈希与 base64、压缩、CLI 参数解析、日志、HTTP server、随机浮点与区间、日期解析与时长类型、临时目录与工作目录。残缺面：

- `http_get` GET-only、HTTP/1.0 close-delimited、不看 status 行（404 当成功）、1MiB 上限，且是 total 签名——失败直接 halt，「抓 API 失败重试」这种最常见脚本模式不可表达。
- net 面无二进制：`send`/`recv` 只走 UTF-8 string，file 面有 `bytes` 而 net 面没有，任何二进制协议不可表达。
- 文件句柄只读：`open_file` 无写模式、无 seek，`read_exact` 短读即错，增量写日志/数据文件不可行。
- 字符串无 `starts_with`/`ends_with`/`repeat`/`rev`，无 builder，手写拼接 O(n²)。
- FFI 仅 C ABI 标量词加 string/bytes 对加单 int 句柄；无结构体传值、无回调、无 host-triple 选择。

### 3.4 工具链（对 rust-analyzer、cargo）

无 `ds publish`：registry 是本地目录或 shell out 系统 git（`ds-pkg/src/remote.rs:13`），发布要手工编辑 index 行文件；依赖精确 (ver, hash) 钉死无 semver range（无漂移是优点，但生态起步后没有升级工作流）。调试器与采样 profiler 在 VM API 层实现并测试（`ds-vm/src/vm/debug.rs:70-298`），CLI 无门面。REPL 核心强（括号续读、失败回滚、语句帧持久化），外围裸：无 TAB 补全、Ctrl-C 直接杀进程、开括号续行吞 `:` 命令。LSP 已有 hover（带 `///` 文档）、definition、references、rename、semantic tokens、auto-import、增量同步；缺 workspace/symbol、inlay hints、signature help、code actions；rename 对 registry 依赖的名字永久拒绝（内容寻址 bundle 无磁盘文件，裁决为 vendoring 动作）。测试框架只有 exit-0 脚本加 assert 族，无过滤、无并行。

## 4. Bug 清单

### 4.1 正确性

| 编号 | 问题 | 严重度 | 证据 | 核实 |
|---|---|---|---|---|
| B1 | 脚本顶层 `?` 静默 no-op：`const text = read_file("missing")?` 后程序以 0 退出、零输出、后续语句照跑；既不窄化绑定、不拒绝检查、也不传播。fn 内同写法正确传播或被拒，两种位置行为不一致 | blocker | 探针 t18/t19：`read_file` 缺文件后 `println("nope")` 照印，exit 0；`"12x".parse_int()?` 后的语句照跑 | 已复现（评审者二次复核） |
| B2 | 组合子嵌套无 Rust 栈护栏：`call_hosted_in` 逐层嵌套 `execute_host_step`，递归加组合子深度大时裸 SIGSEGV/abort，不走 Trap，deinit 不运行。值栈的 `Trap::StackOverflow` 覆盖不到这条路径。11-27 C3 同源，未修 | major | `crates/ds-vm/src/vm/host.rs:91`；`rec(100)` 在 debug 构建下 abort 的探针在上一轮已复现 | 代码核对（上一轮已复现） |
| B3 | 尾调用循环是取消与超时的观察盲区：CALLT 转移处 `jump!` 的取消观察点与 race deadline poll 都不可达，nursery cancel 与 shutdown 切不掉自尾递归死循环的 child，`timeout` 对体内是 CALLT 循环的 racer 永不答 `timed_out`——与 fuel-quanta 裁决文句（one quanta bounds the cut latency）冲突；DS4009 只拒了裸尾调用 race，racer 体内的尾循环无法在 lowering 静态拒绝 | major | `crates/ds-vm/src/vm/execute.rs` OP_CALLT 臂（约 :1612 起），`poll_race_deadline` 只挂在 `t <= pc.0` | 代码核对 |
| B4 | 穷尽性把带值测试的成员臂算作覆盖整个原子：`enum e { foo(int), bar }` 下 `match x { foo(1) => ..., bar => ... }` 过 `ds check`（exit 0），`ds run` 才被 DS4009 拒且消息自认 the checker accepted it；conformance 的 typecheck 关卡放过这类程序 | major | `crates/ds-check/src/type_of/flow.rs:126-152` 无条件累加臂覆盖，`pattern.rs:365-400` 的 `case_cover` 对 `foo(1)` 照放 `foo` 原子；探针 m2.ds：check 过、run 拒 | 已复现 |
| B5 | `ds run x.ds \| head` 触发 `trap: output write failed: BrokenPipe` 加整段回溯，exit 1；Unix 过滤器习惯全线翻车 | major | print/println 写失败映射 `Trap::OutputWrite`（`ds-vm/src/vm/trap.rs:304`），无 `ErrorKind::BrokenPipe` 静默退出分支 | 已复现 |
| B6 | 引用环永久泄漏：two-hook collector 未建，`x.push(x)` 合法、无诊断、无兜底 | major | `crates/ds-vm/src/object/rc.rs:265` 的死级联只沿子树走；11-27 C11 由推断变实证 | 代码核对 |
| B7 | native artifact 的 target 字段从不参与 host 匹配：manifest 只验语法，one-slot 规则又使同 name 不能声明两个 target 变体，Windows 主机上装 Linux .so 要到 dlopen 才炸，多平台 native 依赖无法用一张 manifest 表达 | major | `ds-pkg/src/manifest.rs:114-123`、`resolve.rs:600-640`、`ds-cli/src/bind.rs:97-125` | 代码核对 |
| B8 | `net_recv` 把无效 UTF-8 归类为 `refused`：重试逻辑匹配 `refused` 会误判，taxonomy 里明明有 `utf8_err` 不用 | minor | `crates/ds-vm/src/net.rs:842-854` 的 `String::from_utf8` 失败落 `NetClass::Refused` | 代码核对 |

### 4.2 诊断与分层

| 编号 | 问题 | 严重度 | 证据 | 核实 |
|---|---|---|---|---|
| D1 | `hex(i64::MIN)` 溢出 trap：`n < 0` 分支的 `-n` 溢出，文档只说负数保符号未记录该 trap（`abs` 有记录会 trap，`hex` 没有） | minor | `crates/ds-stdlib/src/ambient.ds:351-353`；探针：`(-9223372036854775807 - 1).hex()` → `trap: integer overflow` 指向 ambient.ds:353 | 已复现（评审者二次复核） |
| D2 | trait 重定义被报两次，第二次缺次要跨度：resolve 层已报双跨度 DS2005，声明预约层 `ItemKind::Trait` 臂再报一条裸的；struct/tag/case 重定义都只报一次 | minor | `crates/ds-check/src/resolve/package.rs:1424` 与 `decls/reserve.rs:336-350`；探针 d2.ds | 已复现 |
| D3 | `"a" + 1` 报 "arithmetic needs numeric operands [B7]"：应引用 B8（concat 不可用）并给建议；同文件 mixed int/float 分支反而有 `Suggestion::Replace`，质量不对齐 | minor | `crates/ds-check/src/type_of/ops.rs:307` 兜底消息；探针 n3.ds | 已复现 |
| D4 | `?` 包含性失败报 "lambda body has type parse_err, not contained in int"：用户代码里没有 lambda，也没提 `?` 与返回 union，新手无从下手 | minor | 探针 t20.ds；定位在 ds-check 的错误传播报错路径 | 已复现 |
| D5 | 过期文案 "the stdlib traits arrive at M3"：M3 完成数周，字符串不可迭代与 union 未提取两类高频新手错都带出这句 | minor | `crates/ds-check/src/type_of/flow.rs:263-268` | 已复现 |
| D6 | REPL 开括号续行吞掉 `:` 命令：`boom(` 后 `:quit` 被当普通文本积累，会话以 EOF 加语法错误收尾 | minor | `ds-cli/src/repl.rs:1013` 的 read_submission | 已复现 |

### 4.3 fuzz 与验证缺口

- `fuzz/` 六个目标不含 ds-fmt（幂等加 AST 保持是最便宜的属性），不含 parse 到 run 的端到端差分腿（DS4009 类 checker-lowerer 缝隙目前只靠 golden 语料兜），不含 ds.pkg 的 manifest/registry 行文件解析（手写解析器有 1162/1204/1410 行畸形用例但无持续模糊）。前端侧 fuzz 有语法引导生成器（`check_gen.rs`），这是同类项目里罕见的认真投入，缺口只在覆盖面。
- checker 放行而 lowering/VM 假设破裂的致命错排在 VM 侧走查（dispatch、CALL 家族、RC、KSTR、channel/nursery 状态机、death cascade、slide ABI）未发现；但「check 加 lower 加 run 差分比对解释器 oracle」的腿不存在，H3.5 per-shape 实例化与 checker 记录不一致这类静默错排当前没有系统性防线。
- 非测试代码 panic 审计干净：ds-parse/ds-fmt/ds-diag 为零，ds-check 仅 2 处已守卫 `unreachable!`；VM 侧 `Objects::free` 的计数漂移 tripwire panic 是 fuzz 覆盖的审计设计，非缺陷。

## 5. 性能优化点

### 5.1 VM 热路径（按预估收益排序，数据来自仓库提交的 Callgrind pin 表）

| 编号 | 优化点 | 预估收益 | 证据 |
|---|---|---|---|
| P1 | 释放槽位检查：加载期 body validation 已逐字验证 canonicity，release 下把 `read_i64`/`write_slot`/`read_value` 的越界加判别检查变 `debug_assert!`，手工拼装/宿主路径保留验证开关 | 标量/算术 kernel 20-40% | `value.rs:344/537/184`；scalar_dispatch 6.66G Ir / 5M 迭代（kernel 本体约 13 uop/迭代）即 >100 Ir/uop，CPython 3.14 约 20-60 |
| P2 | 组合子编译期融合（D3 章程欠账）：对字面量 lambda 的 `xs.map(...)` 在 lowering 直接展开成 uop 循环，callee 静态已知，per-shape 实例化机器已在 | combinators kernel 3-5x（472ms → <150ms） | D3 承诺 fused into loops by the compiler；现实是 Rust 循环加 `call_hosted`（`vm/host.rs:91`），reentry pin 833 Ir/元素 |
| P3 | KSTR 命中行免内容重验证：pinned（intern_borrow）行内容在版本生命周期内不可变、id 稳定，每次命中的 `is_live_str_with` O(len) 全内容比较是纯冗余；claiming 行首次验证即可 | 字符串字面量密集循环加载路径 2-3x | `vm/site.rs:715` 加 `object/text.rs:266`；string_temp borrowing 979 Ir/迭代中每次加载含 memcmp 加表查找 |
| P4 | CALLT 走 call_hit 同级快路径：OP_CALL 先探 `call_hit` 直接推帧，OP_CALLT 每次物化 `Resolved` 加 `SiteFacts` clone（内含 `Arc` inc）加双跳读 target 布局 | 尾调用密集 10-20% | `execute.rs:1406` vs `:1612` |
| P5 | 栈 Segment 扁平化为 `Vec<Word>`：两级寻址 `chunks[i >> 8][i & 255]` 每条 uop 约 3 次槽访问全部双载入；分块的地址稳定性只有测试消费；1Mi 词上限等于 16MiB 单块分配完全可行 | 全 kernel 5-15%，几乎零风险 | `fiber.rs:213/292` |
| P6 | IC 条目携带 callee 帧上下文：每次 transfer 后重新执行 `registry.pinned(version).functions()[func]`（Vec 索引加 Arc 解引用），命中缓存时可直接用条目里的 (code, slots, body_len, pool) | 调用密集（fib）5-10% | `execute.rs:55` |
| P7 | 超指令扩容：现有 5 个 census 驱动的融合对（`value.rs:638-726`），明显补充是 `AddI64 + LtI64 + JmpifNot` 循环尾三连、`MOV` 加算术、RET 快化；BL-4 的机制在，覆盖面保守 | 5-15% | `opcode_census.rs` 工具已在 |
| P8 | COW 计数读的静态消解（D2 落地自认欠账）：placement pass 对唯一接收者（自帧出生、无别名逃逸）可证明 rc==1，略掉 `count_is_unique` 读与应答字重存；mutation kernel 值语义 +13.6% 指令税 | 变异 kernel 收回约 12% | `object/heaps.rs:458`；落地记录明文 still owes |
| P9 | 回边取消检查减载：`jump!` 宏每个 taken backward branch 做 3-4 次载入（shutdown flag、pool、nurseries），帧进入时缓存「本帧是否可能被观察」（无 nursery 且无 shutdown 请求的纯计算帧整个跳过） | P1 之后的小头 | fuel-quanta 裁决实测 +0.06-0.21% 全进程 Ir |
| P10 | `concat_lists` 去中间 Vec：现有实现 `Vec` 中转再逐 Ref acquire 复制，违反 pitfalls 已记录的 copy natives 单 Vec 纪律 | 小 | `object/list.rs` |
| P11 | 值表示压缩到 8 字节（niche 打包）：BL-2 禁的是 NaN-boxing 与 per-slot tag，design-decisions B4/H 明文保留 `t \| none` niche packing 为合法 pass；`RefId` 的 fiber 位可压到 u16，i64 槽容纳全部七种判别 | 内存带宽受限 kernel 10-25%，工程量大（ABI 帧布局与 dsmod 兼容窗口，pre-1.0 可接受） | `value.rs:44` |

P1 加 P3 加 P5 合计有望把 fib/loops-arith/strings 拉到与 CPython 3.14 打平以上；P2 直接决定函数式风格代码的观感；之后才轮到 P11 与 tier 2。

### 5.2 前端

核心数据结构选型正确（`Ty` u32 句柄、hash-cons universe、排序切片线性集合运算、`FxHashMap`），无结构性反模式。可改点：

- `Job { src: String }` 每任务整份拷贝源过线程界，`Files` 已是 `Arc<str>` 注册表，改传 `Arc<str>` 是一行级修复。
- `pattern_walk` 每个模式节点 `members(scrut).to_vec()`，match 密集代码是 checker 热路径；`cover_ty` 是 O(n²) 次 union 加 intern，改为对 `covered` 排序去重后一次 `intern_sorted`（`type_of/pattern.rs:60`、`flow.rs:88`）。
- `Universe::solve` 无按表达式 memo，`~Copyable` 每次注解求解全宇宙扫描一遍 complement（`universe.rs:565` 附近）；`full_ty`/`atom_tys` 已有 mint 清除机制的按需缓存先例，`~T` 结果同样可挂。
- `Universe: Clone` 整体深拷给 lowerer 是一次性成本，但块粒度增量落地后每次续期重算都要付，记录为增量路线上的已知税。
- 预算机制（DS1017/1018）实测成本可忽略（单遍字节表驱动，失败路径才重解析），设计没有可挑剔处。

### 5.3 标准库算法

`zip`、`enumerate`、`take`、`scan` 用 `out = out.concat([(x)])` 逐元素全量拷贝（`ambient.ds:598-657`、`bodied.ds:90`），`pad_left/pad_right` 逐字符重建字符串（`:373-395`）。同一 debug 二进制 `mono()` 对照实测：`enumerate(20000)` 6.16s、`take(20000)` 3.14s、`zip(5000×5000)` 38.49s、`pad_left(30000)` 346ms，原生 push/join/sort 基线分别是 38ms、2.7ms、113ms。配对两列数据是第一个真实数据处理的最高频动作，40 秒不可用。修复方向：逐元素 `push`（均摊）或原生 seam，每处 S。`char_at` 按字符索引 O(n) 扫描，json 解析器逐字符走它，与手写拼接叠加成 O(n²) 家族。

## 6. 生产卡点与工效学

- `println(42)` 编译失败，必须 `println("${x}")`：教科书第一个脚本就要学插值（S2，仍成立）。字符串不可迭代（`for c in "héllo"` 拒绝），map 无字面量，`.ok`/`.err` handler 参数标注到处都是（`argv.get(0).ok((w: string) => w).err((_: none) => "")`）。
- 修一错看一错的诊断迭代（3.2 无错误恢复），加包粒度全量 re-check。
- checker 绿、lowering 拒是系统性分层问题：用户在类型检查通过后才发现写法不可用（4.1 B4、`~Copyable` per-span 族）。
- 顶层必答 union 的处理啰嗦：`fs_list` 之类要么 `main -> () | io_err` 加 `?`、要么带标注的 `.err` handler，脚本第一行就要选一遍；而选了 `?` 又撞 B1 的静默 no-op。
- hex/加密/base64/正则/路径四项缺失叠加 `http_get` 不可 catch，意味着日志清洗、校验、API 抓取三类主负载脚本今天都写不全。
- Windows 支持存在结构性盲点：native artifact 不看 host triple（B7），reactor 无 IOCP 落点，CI 矩阵只有 ubuntu 与 windows 两档。
- 环泄漏（B6）与尾调用取消盲区（B3）对长驻进程是硬风险：只能 kill 进程。
- 值得保护的工效学资产：错误 union 模型一致性（`?`/`.ok`/`.err`/`map_err`/`box_err` 一套到底）、诊断双跨度加 witness 加 did-you-mean 加机器可读建议（接近 rustc）、句柄线性性加 deinit 恰好一次、REPL 失败回滚与语句帧持久化、内容寻址缓存的域标签加竞态测试、tutorial fence 全量 golden 化、Ir pin 随树断言（0.1% 容差）。

## 7. 建议顺序

1. B1 顶层 `?` 静默 no-op：吞错且以 0 退出，正确性问题，修复面在脚本折叠与 `?` 检查的交互。
2. B2 组合子栈护栏（reentry 深度计数答结构化 trap）加 B3 CALLT 扣 fuel tick 走同一 race poll：两个都是 S 到 M，进程健壮性的最后两块。
3. 5.3 的 @std 二次方成员换 push/原生 seam；B5 BrokenPipe 静默退出；顺手 D1 的 hex 溢出与 D5 过期文案。
4. P1/P3/P5 三个低风险 VM 优化（debug_assert 化、KSTR 免验、栈扁平化），随后 P4/P6；P2 组合子融合进 lowering。
5. B4 穷尽性缝隙收进 checker（带值测试臂要求后续 no-test 臂或 catchall，F4 原文如此规定）；D2/D3/D4 诊断质量对齐；补 parse 到 run 差分 fuzz 腿与 ds-fmt fuzz。
6. `http_get` 错误化（union 化答 status/headers/body）加 net 二进制面加文件写句柄——三个 IO 面的广度补齐。
7. `ds publish`/registry 流程、debugger/profiler 的 CLI 门面、LSP signature help 与 inlay hints。
8. B6 two-hook collector 与 B7 host-triple 选择需要设计裁决，单列不混进执行队列。

排序理由：1 到 3 全是 S 级修复，先消除正确性与可用性硬伤；4 是拉平 CPython 的最短路径；5 收拢分层与验证面；6 到 7 解锁主负载脚本与生态；8 是表示级与裁决级工作。

## 8. 应当保护的部分

TCO 实测兑现（互调千万次栈不增长，验收标准是 `max_stack_len` 恒定）；拆箱承诺完整兑现；IC 在调用、字调用、泛型分发、字面量四处齐备且正确性不依赖缓存；精确非原子 RC 加尺寸类复用池加迭代式死亡级联的内存底座；`ref[t]` 的 O(1) 世代检查把 arena bypass 税从 3.47x 压到 2.67x 有实测；启动延迟；诊断工程（poison 纪元、级联抑制、跨文件次要跨度）；缓存与包解析的防御性设计（域标签、temp 加 rename、自校验 store、竞态测试）；fuzz 语法生成器；Callgrind Ir pin 随树断言加 opcode census 驱动的超指令选择；pitfalls 登记簿每条带失效案例与决策号。这套工程纪律是同类 pre-1.0 项目里罕见的，后续所有优化都应当沿用它的验证方式。

## 9. 证据来源

- `docs/en/design-decisions.md`、`docs/en/status.md`、`docs/en/pitfalls.md`、`docs/en/tutorial.md`、`docs/en/reference.md`
- `docs/reviews/2026-11-24-usability-limitations.md`、`docs/reviews/2026-11-27-gap-analysis-and-roadmap.md`（基线）
- `benchmarks/results/2026-11-21-kernels.jsonl`、`crates/ds-pins/tests/pin_bake.rs`（提交的 Ir pin 表）
- `crates/ds-vm/src/vm/{execute,host,site,fiber,stack,trap}.rs`、`crates/ds-vm/src/{value,object/rc,object/heaps,object/text,net,fsys,reactor}.rs`、`crates/ds-vm/src/vm/debug.rs`
- `crates/ds-check/src/type_of/{flow,pattern,ops}.rs`、`crates/ds-check/src/{universe,resolve/package,decls/reserve}.rs`、`crates/ds-parse/src/lexscan.rs`
- `crates/ds-stdlib/src/{ambient,bodied}.ds`
- `crates/ds-cli/src/{repl,bind,run}.rs`、`crates/ds-pkg/src/{remote,manifest,resolve}.rs`、`crates/ds-ffi/src/{marshal,word}.rs`、`crates/ds-query/src/lib.rs`
- 评审者在 `target/debug/ds` 上运行的约 40 个探针程序（前端 m/d/n/i/l/o/e/t/x/r 系列、生态 t 系列、评审者二次复核 6 条）
- 三份 subagent 详细报告：性能 pin 读数、探针输出与全部行号证据的原始记录
