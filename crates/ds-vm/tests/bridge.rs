//! The threadpool bridge's e2e: hand-assembled programs over the std platform's net face and
//! local listeners, hermetic (no external network). The bridge is a host opt-in beside the
//! reactor, its default off:
//!
//! - a parked op answered by the bridge while the executor keeps driving other fibers: two nursery
//!   children each park on their own recv, the peers write late, and the join answers both inside
//!   one wait's wall time (the serialized blocking twin needs both waits back to back) — the accept
//!   row parks the same way.
//! - a completion delivered after the twin's thread finished: the fiber parks with the host not
//!   driving, the peer writes, the twin posts, and only the later join drains the answer.
//! - a teardown while an op is parked: the cut drops the wait row, the twin's bound ends its
//!   thread, and the VM's death joins it — no dangling interest, no hang.
//! - a byte-identical run of the same program with the bridge off: the round trip prints and
//!   answers the same bytes over the blocking twin, so parity is the pixels, not the route.
//! - the owned `http_get` exchange answers the local server from a side thread.
//! - the dial (`net_connect`) parks the same way: the twin owns the whole exchange, the posted
//!   handle answers value-identical to the blocking path, and a cut while it parks leaves no thread
//!   behind.
//!
//! The readiness-shaped rows still without a twin — the staged TLS machines, `net_accept_tls`,
//! and the proc pidfd rows — keep their blocking natives under the bridge, the reactor the
//! only face that serves them (a recorded boundary, bounded where the reactor's quiet accept
//! is unbounded).

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    thread,
    time::{Duration, Instant},
};

use ds_mod::{Constant, FuncRefKey, Function, Module, TargetClass};
use ds_vm::{
    Const, ConstFuncRef, FrameAnswer, FunctionDef, IoScheduler, ModuleRegistry, ModuleVersion,
    Value, Vm,
    abi::{
        ConstIdx, FrameLayout, SlotType,
        SlotType::{I64, Raw, Ref},
        uop::Uop,
    },
    assemble,
    native::{PLATFORM_IO_OK, PLATFORM_NET_OTHER},
    platform::{
        Capability, OP_HTTP_GET, OP_NET_ACCEPT, OP_NET_CLOSE, OP_NET_CONNECT, OP_NET_LISTEN,
        OP_NET_LISTENER_CLOSE, OP_NET_LOCAL_ADDR, OP_NET_RECV, OP_NET_SEND, OP_PRINTLN, Platform,
        STD_NAME,
    },
    splice_park,
};

fn k(idx: u16) -> ConstIdx {
    ConstIdx(idx)
}

fn platform(index: u32) -> Const {
    Const::FuncRef(ConstFuncRef::Named {
        module: STD_NAME.into(),
        func: index,
    })
}

/// The shared pool, copied per function: the listener quartet, the connection trio, the
/// console write, the recv cap immediate, and the fetch op.
fn pool() -> Vec<Const> {
    vec![
        platform(OP_NET_LISTEN),         // k0
        platform(OP_NET_LOCAL_ADDR),     // k1
        platform(OP_NET_ACCEPT),         // k2
        platform(OP_NET_RECV),           // k3
        platform(OP_PRINTLN),            // k4
        platform(OP_NET_SEND),           // k5
        platform(OP_NET_CLOSE),          // k6
        platform(OP_NET_LISTENER_CLOSE), // k7
        Const::I64(4096),                // k8: net_recv max_bytes
        platform(OP_HTTP_GET),           // k9
        platform(OP_NET_CONNECT),        // k10
        Const::Str("bridge".into()),     // k11: the send probe's line
    ]
}

fn def(name: &str, slots: &[SlotType], params: usize, args: usize, body: &[Uop]) -> FunctionDef {
    FunctionDef {
        name: name.into(),
        layout: FrameLayout::new(slots.to_vec(), params, args).expect("valid fixture layout"),
        pool: pool(),
        code: assemble(body).expect("fixture body encodes"),
    }
}

fn registry(defs: Vec<FunctionDef>) -> ModuleRegistry {
    let mut reg = ModuleRegistry::new();
    reg.install_platform(Platform::new("std", &[
        Capability::Net,
        Capability::Console,
    ]));
    reg.install(ModuleVersion::new("bridge", defs).expect("valid fixture module"));
    reg
}

/// A loopback listener answering its address and the accepted peer's writer half.
fn listener() -> (TcpListener, SocketAddr) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
    let addr = listener.local_addr().expect("local address");
    (listener, addr)
}

fn accept(listener: &TcpListener) -> TcpStream {
    listener.accept().expect("acceptor accepted").0
}

/// A loopback address whose dial hangs: the listener's accept queue filled with held
/// dials, the kernel dropping every further SYN — the blackhole the cut-while-connecting
/// pin parks against. `None` where the fill failed (a host tuning the queue past the
/// holders' reach), the pin needing the hang and never a flake.
fn blackhole() -> Option<(SocketAddr, Vec<TcpStream>)> {
    let listener = TcpListener::bind("127.0.0.1:0").expect("loopback listener");
    let addr = listener.local_addr().expect("local address");
    let mut holders = Vec::new();
    for _ in 0..4096 {
        match TcpStream::connect_timeout(&addr, Duration::from_millis(1000)) {
            Ok(peer) => holders.push(peer),
            // the queue filled: the next dial hangs to its own bound
            Err(_) => return Some((addr, holders)),
        }
    }
    None
}

/// A VM over `defs` with the bridge opted in and no reactor: the host without a readiness
/// driver, the bridge's own case.
fn bridged_vm(defs: Vec<FunctionDef>, bound: Duration) -> Vm {
    let mut vm = Vm::new(registry(defs));
    vm.capture_output();
    vm.set_net_timeout(bound);
    vm.enable_threadpool_bridge();
    vm
}

/// The same VM with neither a reactor nor the bridge: the blocking twins, the parity base.
fn blocking_vm(defs: Vec<FunctionDef>) -> Vm {
    let mut vm = Vm::new(registry(defs));
    vm.capture_output();
    vm
}

/// `(host: string, port: int) -> word`: bind the listener, answering its handle (or the
/// failure's message word).
fn bind_lid_def() -> FunctionDef {
    def("bind_lid", &[Ref, I64, Raw, Raw], 2, 2, &[
        Uop::Funcf { frame_slots: 4 },
        Uop::Mov { dst: 2, src: 0 },
        Uop::Mov { dst: 3, src: 1 },
        Uop::Call {
            callee: k(0),
            nargs: 2,
        },
        Uop::Ret { src: 3 },
    ])
}

/// `(lid: int) -> string`: the bound listener's local address.
fn local_addr_def() -> FunctionDef {
    def("local_addr", &[I64, Raw], 1, 1, &[
        Uop::Funcf { frame_slots: 2 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Call {
            callee: k(1),
            nargs: 1,
        },
        Uop::Ret { src: 1 },
    ])
}

/// `(conn: int) -> string`: one recv, the payload (or the failure span's message word).
fn recv_child_def() -> FunctionDef {
    def("recv_child", &[I64, Raw, Raw], 1, 2, &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kimm { dst: 2, kidx: k(8) },
        Uop::Call {
            callee: k(3),
            nargs: 2,
        },
        Uop::Ret { src: 2 },
    ])
}

/// `(conn: int) -> word`: one recv, returning the answer span's tag word — the `net_err`
/// member the failure answers (the overlay's tag rides the call's first arg slot).
fn recv_tag_def() -> FunctionDef {
    def("recv_tag", &[I64, Raw, Raw], 1, 2, &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kimm { dst: 2, kidx: k(8) },
        Uop::Call {
            callee: k(3),
            nargs: 2,
        },
        Uop::Ret { src: 1 },
    ])
}

/// `(conn: int) -> string`: one send of the pool's marker, answering the send's span payload
/// word.
fn send_child_def() -> FunctionDef {
    def("send_child", &[I64, Raw, Raw], 1, 2, &[
        Uop::Funcf { frame_slots: 3 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Kstr {
            dst: 2,
            kidx: k(11),
        },
        Uop::Call {
            callee: k(5),
            nargs: 2,
        },
        Uop::Ret { src: 2 },
    ])
}

/// `(lid: int) -> string`: accept one connection, recv the peer's line, print it, echo it
/// back, close both handles, answer the line — the parity round trip.
fn serve_def() -> FunctionDef {
    def(
        "serve",
        &[I64, I64, Raw, SlotType::Bool, Raw, Raw],
        1,
        2,
        &[
            Uop::Funcf { frame_slots: 6 },
            // accept(lid)
            Uop::Mov { dst: 4, src: 0 },
            Uop::Call {
                callee: k(2),
                nargs: 1,
            },
            Uop::TagTestNot {
                dst: 3,
                src: 4,
                tag: PLATFORM_IO_OK,
            },
            Uop::Jmpif {
                cond: 3,
                target: 24,
            },
            Uop::Mov { dst: 1, src: 5 },
            // recv(conn, cap)
            Uop::Mov { dst: 4, src: 1 },
            Uop::Kimm { dst: 5, kidx: k(8) },
            Uop::Call {
                callee: k(3),
                nargs: 2,
            },
            Uop::TagTestNot {
                dst: 3,
                src: 4,
                tag: PLATFORM_IO_OK,
            },
            Uop::Jmpif {
                cond: 3,
                target: 24,
            },
            Uop::Mov { dst: 2, src: 5 },
            // println(line)
            Uop::Mov { dst: 4, src: 2 },
            Uop::Call {
                callee: k(4),
                nargs: 1,
            },
            // send(conn, line)
            Uop::Mov { dst: 4, src: 1 },
            Uop::Mov { dst: 5, src: 2 },
            Uop::Call {
                callee: k(5),
                nargs: 2,
            },
            Uop::TagTestNot {
                dst: 3,
                src: 4,
                tag: PLATFORM_IO_OK,
            },
            Uop::Jmpif {
                cond: 3,
                target: 24,
            },
            // close(conn), close(lid)
            Uop::Mov { dst: 4, src: 1 },
            Uop::Call {
                callee: k(6),
                nargs: 1,
            },
            Uop::Mov { dst: 4, src: 0 },
            Uop::Call {
                callee: k(7),
                nargs: 1,
            },
            Uop::Ret { src: 2 },
            // the failing call's message payload
            Uop::Ret { src: 5 },
        ],
    )
}

/// `(lid: int) -> int`: accept one connection, send the pool's marker over it, close both
/// handles, answer the accepted handle — the parked accept's own probe.
fn accept_send_child_def() -> FunctionDef {
    def(
        "accept_send_child",
        &[I64, I64, SlotType::Bool, Raw, Raw],
        1,
        2,
        &[
            Uop::Funcf { frame_slots: 5 },
            Uop::Mov { dst: 3, src: 0 },
            Uop::Call {
                callee: k(2),
                nargs: 1,
            },
            Uop::TagTestNot {
                dst: 2,
                src: 3,
                tag: PLATFORM_IO_OK,
            },
            Uop::Jmpif {
                cond: 2,
                target: 16,
            },
            Uop::Mov { dst: 1, src: 4 },
            // send(conn, marker)
            Uop::Mov { dst: 3, src: 1 },
            Uop::Kstr {
                dst: 4,
                kidx: k(11),
            },
            Uop::Call {
                callee: k(5),
                nargs: 2,
            },
            Uop::TagTestNot {
                dst: 2,
                src: 3,
                tag: PLATFORM_IO_OK,
            },
            Uop::Jmpif {
                cond: 2,
                target: 16,
            },
            // close(conn), close(lid)
            Uop::Mov { dst: 3, src: 1 },
            Uop::Call {
                callee: k(6),
                nargs: 1,
            },
            Uop::Mov { dst: 3, src: 0 },
            Uop::Call {
                callee: k(7),
                nargs: 1,
            },
            Uop::Ret { src: 1 },
            // the failing call's message payload
            Uop::Ret { src: 4 },
        ],
    )
}

/// `(url: string) -> string`: the owned `http_get` exchange's probe.
fn fetch_def() -> FunctionDef {
    def("fetch", &[Ref, Raw, Raw, Raw, Raw, Raw], 1, 4, &[
        Uop::Funcf { frame_slots: 6 },
        Uop::Mov { dst: 2, src: 0 },
        Uop::Call {
            callee: k(9),
            nargs: 1,
        },
        Uop::Ret { src: 5 },
    ])
}

/// `(host: string, port: int) -> int`: connect and answer the handle.
fn connect_def() -> FunctionDef {
    def("connect", &[Ref, I64, Raw, Raw], 2, 2, &[
        Uop::Funcf { frame_slots: 4 },
        Uop::Mov { dst: 2, src: 0 },
        Uop::Mov { dst: 3, src: 1 },
        Uop::Call {
            callee: k(10),
            nargs: 2,
        },
        Uop::Ret { src: 3 },
    ])
}

/// Binds a listener inside the VM, answering its handle and its address.
fn bind(vm: &mut Vm) -> (i64, SocketAddr) {
    let host = vm.intern_str("127.0.0.1");
    let answer = vm
        .run("bridge", "bind_lid", &[host, Value::I64(0)])
        .expect("the bind fixture runs");
    let lid = match answer.as_slice() {
        [Value::I64(lid)] => *lid,
        other => panic!("the bind answered no handle: {other:?}"),
    };
    let answer = vm
        .run("bridge", "local_addr", &[Value::I64(lid)])
        .expect("the local addr fixture runs");
    let addr = answer_string(vm, &answer);
    (lid, addr.parse().expect("the local address parses"))
}

/// One connect: under the bridge the dial parks and the twin answers from its drain,
/// beside no bridge the blocking native answers on the calling thread — the same handle
/// either way, and the peer.
fn connect(vm: &mut Vm, listener: &TcpListener, addr: &SocketAddr) -> (i64, TcpStream) {
    let host = vm.intern_str(&addr.ip().to_string());
    let answer = vm
        .run("bridge", "connect", &[
            host,
            Value::I64(i64::from(addr.port())),
        ])
        .expect("connect lands");
    let conn = match answer.as_slice() {
        [Value::I64(conn)] => *conn,
        other => panic!("connect answered no handle: {other:?}"),
    };
    (conn, accept(listener))
}

/// The payload word of one answer, read as its string.
fn answer_string(vm: &Vm, answer: &FrameAnswer) -> String {
    let [Value::Ref(id)] = answer.as_slice() else {
        panic!("the answer is a string ref, got {answer:?}");
    };
    let id = *id;
    vm.objects_of(id)
        .str_at(id.id())
        .expect("the answer names a string")
        .to_owned()
}

/// The spliced session main over one accept: the native call, the park spliced before its
/// `RET` — the host executor seam's own shape.
fn accept_session(lid: i64) -> Module {
    let main = Function::new(
        "main".to_owned(),
        FrameLayout::new(vec![Raw, Raw, Raw], 0, 2).expect("layout"),
        vec![
            Constant::I64(lid), // k0: the listener
            Constant::FuncRef {
                key: FuncRefKey::Native(STD_NAME.into()),
                func: OP_NET_ACCEPT,
            }, // k1: the accept
        ],
        vec![
            Uop::Funcf { frame_slots: 3 },
            Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(0),
            },
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            },
            Uop::Ret { src: 2 },
        ],
    )
    .expect("valid");
    let module = Module::new(
        "repl",
        TargetClass::Bytecode,
        ds_mod::Hash128::compute(b"bridge-accept"),
    );
    splice_park(module.with_function(main), "main", 3).expect("the splice lands")
}

/// The same seam over the owned `http_get` exchange.
fn fetch_session(url: &str) -> Module {
    let main = Function::new(
        "main".to_owned(),
        FrameLayout::new(vec![Raw, Raw, Raw, Raw, Raw], 0, 4).expect("layout"),
        vec![
            Constant::Str(url.to_owned()), // k0: the URL
            Constant::FuncRef {
                key: FuncRefKey::Native(STD_NAME.into()),
                func: OP_HTTP_GET,
            }, // k1: the exchange
        ],
        vec![
            Uop::Funcf { frame_slots: 5 },
            Uop::Kstr {
                dst: 1,
                kidx: ConstIdx(0),
            },
            Uop::Call {
                callee: ConstIdx(1),
                nargs: 1,
            },
            Uop::Ret { src: 4 },
        ],
    )
    .expect("valid");
    let module = Module::new(
        "repl",
        TargetClass::Bytecode,
        ds_mod::Hash128::compute(b"bridge-fetch"),
    );
    splice_park(module.with_function(main), "main", 3).expect("the splice lands")
}

/// The same seam over one dial: the host and port the twin exchanges.
fn connect_session(host: &str, port: i64) -> Module {
    let main = Function::new(
        "main".to_owned(),
        FrameLayout::new(vec![Raw, Raw, Raw, Raw], 0, 2).expect("layout"),
        vec![
            Constant::Str(host.to_owned()), // k0: the host
            Constant::I64(port),            // k1: the port
            Constant::FuncRef {
                key: FuncRefKey::Native(STD_NAME.into()),
                func: OP_NET_CONNECT,
            }, // k2: the dial
        ],
        vec![
            // the call's staged tail names the last two slots: the host's ref word, the
            // port's i64 word; the parked answer overlays the tail's last slot
            Uop::Funcf { frame_slots: 4 },
            Uop::Kstr {
                dst: 2,
                kidx: ConstIdx(0),
            },
            Uop::Kimm {
                dst: 3,
                kidx: ConstIdx(1),
            },
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            },
            Uop::Ret { src: 3 },
        ],
    )
    .expect("valid");
    let module = Module::new(
        "repl",
        TargetClass::Bytecode,
        ds_mod::Hash128::compute(b"bridge-connect"),
    );
    splice_park(module.with_function(main), "main", 4).expect("the splice lands")
}

/// The same seam over one recv.
fn recv_session(conn: i64) -> Module {
    let main = Function::new(
        "main".to_owned(),
        FrameLayout::new(vec![Raw, Raw, Raw], 0, 2).expect("layout"),
        vec![
            Constant::I64(conn), // k0: the connection
            Constant::I64(4096), // k1: net_recv max bytes
            Constant::FuncRef {
                key: FuncRefKey::Native(STD_NAME.into()),
                func: OP_NET_RECV,
            }, // k2: the recv
        ],
        vec![
            Uop::Funcf { frame_slots: 3 },
            Uop::Kimm {
                dst: 1,
                kidx: ConstIdx(0),
            },
            Uop::Kimm {
                dst: 2,
                kidx: ConstIdx(1),
            },
            Uop::Call {
                callee: ConstIdx(2),
                nargs: 2,
            },
            Uop::Ret { src: 2 },
        ],
    )
    .expect("valid");
    let module = Module::new(
        "repl",
        TargetClass::Bytecode,
        ds_mod::Hash128::compute(b"bridge-recv"),
    );
    splice_park(module.with_function(main), "main", 4).expect("the splice lands")
}

/// `(lid: int) -> word`: the bound listener's close, its io union answer unchecked.
fn close_lid_def() -> FunctionDef {
    def("close_lid", &[I64, Raw], 1, 1, &[
        Uop::Funcf { frame_slots: 2 },
        Uop::Mov { dst: 1, src: 0 },
        Uop::Call {
            callee: k(7),
            nargs: 1,
        },
        Uop::Ret { src: 1 },
    ])
}

/// A parked sibling never holds the executor: child A parks on a recv whose peer writes
/// late, and child B's send lands in the meantime — the marker's arrival time is the
/// executor's own, so the blocking twin (which serves A's wait to its end first) answers it
/// only after the late write.
#[test]
fn a_parked_sibling_never_holds_the_executor() {
    let (listener, addr) = listener();
    let mut vm = bridged_vm(
        vec![connect_def(), recv_child_def(), send_child_def()],
        Duration::from_secs(20),
    );
    let wait = Duration::from_millis(400);
    let (conn_a, mut peer_a) = connect(&mut vm, &listener, &addr);
    let (conn_b, mut peer_b) = connect(&mut vm, &listener, &addr);
    let nursery = vm.open_root_nursery();
    // A parks first (spawn order): a pinned executor must serve its wait to the end
    vm.spawn_fiber_in(nursery, "bridge", "recv_child", &[Value::I64(conn_a)])
        .expect("the parked child spawns");
    vm.spawn_fiber_in(nursery, "bridge", "send_child", &[Value::I64(conn_b)])
        .expect("the sending child spawns");
    let started = Instant::now();
    let writer = thread::spawn(move || {
        thread::sleep(wait);
        peer_a.write_all(b"late").expect("the peer writes late");
        peer_a
    });
    // the marker's arrival is the sibling's own running time
    let reader = thread::spawn(move || {
        let mut buf = [0; 16];
        let got = peer_b.read(&mut buf).expect("the marker reads");
        let line = buf[..got].to_vec();
        (line, Instant::now())
    });
    let joined = vm.join_nursery(nursery).expect("the join lands");
    match joined {
        ds_vm::JoinOutcome::Joined(answers) => {
            assert_eq!(answers.len(), 2, "both children landed");
            assert_eq!(answer_string(&vm, &answers[0]), "late");
        },
        other @ ds_vm::JoinOutcome::Failed(_) => panic!("the join failed: {other:?}"),
    }
    let (line, marked_at) = reader.join().expect("the marker lands");
    assert_eq!(line, b"bridge");
    assert!(
        marked_at.duration_since(started) < wait / 2,
        "the sibling ran while the park stood ({:?} vs the late write at {wait:?})",
        marked_at.duration_since(started)
    );
    let _ = writer.join().expect("the writer lands");
}

/// The parked accept does not pin the executor and answers a late peer: the host's own
/// executor seam parks the submission (the blocking twin would hold that drive to the
/// configured bound), the peer's later dial answers through the bridge, and the pump lands
/// the accepted handle.
#[test]
fn a_parked_accept_answers_a_late_peer() {
    let mut vm = bridged_vm(
        vec![
            bind_lid_def(),
            local_addr_def(),
            accept_send_child_def(),
            send_child_def(),
        ],
        Duration::from_secs(20),
    );
    let (lid, addr) = bind(&mut vm);
    vm.install_dsmod(accept_session(lid))
        .expect("the session module installs");
    let started = Instant::now();
    assert_eq!(
        vm.repl_start("repl", "main"),
        Ok(ds_vm::ReplOutcome::WorldParked),
        "the accept parks, the drive never blocks"
    );
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the parked accept never pins the executor ({:?})",
        started.elapsed()
    );
    // the peer dials after the park: the twin's own accept answers it
    let mut peer = TcpStream::connect(addr).expect("the peer dials late");
    thread::sleep(Duration::from_millis(100));
    let answer = match vm.repl_continue(Some(Duration::ZERO)) {
        Ok(ds_vm::ReplOutcome::Parked(answer)) => answer,
        other => panic!("the pump lands the accepted handle: {other:?}"),
    };
    let [Value::I64(conn)] = answer.as_slice() else {
        panic!("the accept answered no handle: {answer:?}");
    };
    // the accepted stream owns the connection face in full: the bridge's send twin answers
    // over it and the peer reads the marker
    let sent = vm
        .run("bridge", "send_child", &[Value::I64(*conn)])
        .expect("the send lands");
    assert!(
        matches!(sent.as_slice(), [Value::I64(0)]),
        "the send answers unit"
    );
    let mut buf = [0; 16];
    let got = peer.read(&mut buf).expect("the peer reads");
    assert_eq!(&buf[..got], b"bridge");
    let staged = vm
        .run("bridge", "local_addr", &[Value::I64(lid)])
        .expect("the listener survives the accept");
    assert_ne!(answer_string(&vm, &staged), String::new());
    vm.repl_teardown();
}

/// The twin's answer lands after its thread finished and the host stopped driving: the
/// submission parks, the peer writes, the twin posts with nothing draining the pool, and a
/// later pump with a zero budget stages the answer at once.
#[test]
fn a_completion_delivered_after_the_twin_finished() {
    let (listener, addr) = listener();
    let mut vm = bridged_vm(
        vec![connect_def(), recv_child_def(), send_child_def()],
        Duration::from_secs(20),
    );
    let (conn, peer) = connect(&mut vm, &listener, &addr);
    vm.install_dsmod(recv_session(conn))
        .expect("the session module installs");
    assert_eq!(
        vm.repl_start("repl", "main"),
        Ok(ds_vm::ReplOutcome::WorldParked),
        "the recv parks"
    );
    let mut peer = peer;
    peer.write_all(b"late").expect("peer writes");
    // the twin finishes and posts while the host drives nothing: the answer stands in the
    // pool, and the zero-budget pump drains it without waiting
    thread::sleep(Duration::from_millis(200));
    let answer = match vm.repl_continue(Some(Duration::ZERO)) {
        Ok(ds_vm::ReplOutcome::Parked(answer)) => answer,
        other => panic!("the pump lands the answer: {other:?}"),
    };
    assert_eq!(answer_string(&vm, &answer), "late");
    vm.repl_teardown();
}

/// The dial parks on the bridge and the completion drains it: the session seam parks the
/// submission (the blocking native would hold the drive), the twin's dial completes into
/// the listener's backlog while nothing drains, the zero-budget pump stages the posted
/// handle at once, and the handle answers the blocking path's own value — the same id the
/// same program mints over the blocking native — and it is live: the marker rides it to
/// the peer the listener hands back.
#[test]
fn a_parked_connect_drains_through_the_completion() {
    let (listener, addr) = listener();
    let mut vm = bridged_vm(
        vec![connect_def(), send_child_def()],
        Duration::from_secs(20),
    );
    vm.install_dsmod(connect_session(
        &addr.ip().to_string(),
        i64::from(addr.port()),
    ))
    .expect("the session module installs");
    let started = Instant::now();
    assert_eq!(
        vm.repl_start("repl", "main"),
        Ok(ds_vm::ReplOutcome::WorldParked),
        "the dial parks, the drive never blocks"
    );
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the parked dial never pins the executor ({:?})",
        started.elapsed()
    );
    // the twin finishes and posts while the host drives nothing: the zero-budget pump
    // stages the posted handle without waiting
    thread::sleep(Duration::from_millis(200));
    let answer = match vm.repl_continue(Some(Duration::ZERO)) {
        Ok(ds_vm::ReplOutcome::Parked(answer)) => answer,
        other => panic!("the pump lands the dial's handle: {other:?}"),
    };
    assert!(
        matches!(answer.as_slice(), [Value::I64(_)]),
        "the dial answered a handle: {answer:?}"
    );
    // the same program over the blocking native answers the same value: parity is the
    // values, not the route
    let mut plain = blocking_vm(vec![connect_def()]);
    let plain_host = plain.intern_str(&addr.ip().to_string());
    let blocking = plain
        .run("bridge", "connect", &[
            plain_host,
            Value::I64(i64::from(addr.port())),
        ])
        .expect("the blocking dial lands");
    assert_eq!(
        blocking.as_slice(),
        answer.as_slice(),
        "the bridged dial answers the blocking path's value"
    );
    // the handle is live: the marker rides it to the accepted peer
    let [Value::I64(conn)] = answer.as_slice() else {
        unreachable!("the handle matched above")
    };
    let staged = vm
        .run("bridge", "send_child", &[Value::I64(*conn)])
        .expect("the send lands");
    assert!(
        matches!(staged.as_slice(), [Value::I64(0)]),
        "the send answers unit"
    );
    let mut peer = accept(&listener);
    let mut buf = [0; 16];
    let got = peer.read(&mut buf).expect("the peer reads");
    assert_eq!(&buf[..got], b"bridge");
    vm.repl_teardown();
}

/// A teardown while the dial parks against a filled accept queue: the cut drops the wait
/// row, the twin's own bound ends its thread, and the VM's death joins it — no thread
/// behind, the scheduler still answering a fresh dial through the same machinery.
#[test]
fn a_teardown_while_the_connect_parks_leaves_no_thread_behind() {
    let Some((blackhole_addr, holders)) = blackhole() else {
        return; // the hang is the fill's own; a host that will not fill the queue skips
    };
    let bound = Duration::from_millis(600);
    let mut vm = bridged_vm(vec![connect_def()], bound);
    let nursery = vm.open_root_nursery();
    let hole_host = vm.intern_str(&blackhole_addr.ip().to_string());
    let child = vm
        .spawn_fiber_in(nursery, "bridge", "connect", &[
            hole_host,
            Value::I64(i64::from(blackhole_addr.port())),
        ])
        .expect("the parked child spawns");
    let outcomes = vm.teardown_nursery(nursery).expect("the teardown lands");
    assert!(
        matches!(outcomes.as_slice(), [ds_vm::ChildOutcome::Cancelled]),
        "the parked child cut: {outcomes:?}"
    );
    assert_eq!(
        vm.fiber_state(child),
        Some(ds_vm::FiberState::Dead),
        "the cut fiber is dead"
    );
    // the scheduler stays healthy: a fresh dial through the same twin machinery answers
    // a handle (the standing twin's quiet seam bounds the pump, its post never named)
    let (listener, addr) = listener();
    let fresh_host = vm.intern_str(&addr.ip().to_string());
    let answer = vm
        .run("bridge", "connect", &[
            fresh_host,
            Value::I64(i64::from(addr.port())),
        ])
        .expect("the fresh dial lands");
    assert!(
        matches!(answer.as_slice(), [Value::I64(_)]),
        "the fresh dial answers a handle: {answer:?}"
    );
    // a twin still dialing ends at its own bound: the death joins it, never hanging the drop
    let started = Instant::now();
    drop(vm);
    drop(listener);
    drop(holders);
    assert!(
        started.elapsed() < bound + Duration::from_secs(3),
        "the death joined the twin inside its bound: {:?}",
        started.elapsed()
    );
}

/// A teardown while the accept parks: the cut drops the wait row, the twin's own bound ends
/// its thread, and the VM's death joins it — no dangling interest, no hang, the VM still
/// usable afterwards.
#[test]
fn a_teardown_while_the_accept_parks_leaves_no_thread_behind() {
    let bound = Duration::from_millis(600);
    let mut vm = bridged_vm(
        vec![bind_lid_def(), local_addr_def(), accept_send_child_def()],
        bound,
    );
    let (lid, _addr) = bind(&mut vm);
    let nursery = vm.open_root_nursery();
    let child = vm
        .spawn_fiber_in(nursery, "bridge", "accept_send_child", &[Value::I64(lid)])
        .expect("the parked child spawns");
    let outcomes = vm.teardown_nursery(nursery).expect("the teardown lands");
    assert!(
        matches!(outcomes.as_slice(), [ds_vm::ChildOutcome::Cancelled]),
        "the parked child cut: {outcomes:?}"
    );
    assert_eq!(
        vm.fiber_state(child),
        Some(ds_vm::FiberState::Dead),
        "the cut fiber is dead"
    );
    // the scheduler stays healthy: a fresh drive answers through the same table
    let staged = vm
        .run("bridge", "local_addr", &[Value::I64(lid)])
        .expect("the listener row survives the cut");
    assert_ne!(answer_string(&vm, &staged), String::new());
    // a twin still polling ends at its own bound: the death joins it, never hanging the drop
    let started = Instant::now();
    drop(vm);
    assert!(
        started.elapsed() < bound + Duration::from_secs(2),
        "the death joined the twin inside its bound: {:?}",
        started.elapsed()
    );
}

/// A byte-identical run of the same program with the bridge off: the round trip prints and
/// answers the same bytes over the blocking twin, so parity is the pixels, not the route.
#[test]
fn the_same_program_answers_byte_identically_without_the_bridge() {
    let run = |bridge: bool| {
        let defs = vec![bind_lid_def(), local_addr_def(), serve_def()];
        let mut vm =
            if bridge { bridged_vm(defs, Duration::from_secs(20)) } else { blocking_vm(defs) };
        let (lid, addr) = bind(&mut vm);
        let peer = thread::spawn(move || {
            let mut peer = TcpStream::connect(addr).expect("the peer dials");
            peer.write_all(b"parity").expect("the peer writes");
            let mut buf = [0; 16];
            let got = peer.read(&mut buf).expect("the peer reads");
            buf[..got].to_vec()
        });
        let answer = vm
            .run("bridge", "serve", &[Value::I64(lid)])
            .expect("the round trip lands");
        let line = answer_string(&vm, &answer);
        let echoed = peer.join().expect("the dialer lands");
        let printed = vm.captured_output().to_vec();
        (line, echoed, printed)
    };
    let bridged = run(true);
    let blocking = run(false);
    assert_eq!(bridged.0, "parity");
    assert_eq!(bridged.1, b"parity".to_vec());
    assert_eq!(
        bridged, blocking,
        "the bridge's route answers the blocking twin's bytes"
    );
}

/// The owned `http_get` exchange answers the local server from a side thread: the submission
/// parks (the blocking exchange would hold the drive to the server's own delay), no machine
/// row and no table transport rides the wait, and a later pump lands the body.
#[test]
fn the_owned_exchange_answers_the_local_server() {
    let server = TcpListener::bind("127.0.0.1:0").expect("loopback server");
    let addr = server.local_addr().expect("local address");
    let server = thread::spawn(move || {
        let (mut stream, _) = server.accept().expect("the server accepts");
        let mut request = [0; 256];
        let _ = stream.read(&mut request).expect("the server reads");
        thread::sleep(Duration::from_millis(200));
        stream
            .write_all(b"HTTP/1.0 200 OK\r\n\r\nbody")
            .expect("the server answers");
        // the close-delimited read needs the peer's end: drop before the fetch's own wait ends
        drop(stream);
    });
    let mut vm = bridged_vm(vec![fetch_def()], Duration::from_secs(20));
    let url = format!("http://{addr}/");
    vm.install_dsmod(fetch_session(&url))
        .expect("the session module installs");
    let started = Instant::now();
    assert_eq!(
        vm.repl_start("repl", "main"),
        Ok(ds_vm::ReplOutcome::WorldParked),
        "the exchange parks, the drive never blocks"
    );
    assert!(
        started.elapsed() < Duration::from_secs(2),
        "the owned exchange never pins the executor ({:?})",
        started.elapsed()
    );
    // the twin's own round trip ends after the server's delay; the zero-budget pump stages
    // the posted body without waiting
    thread::sleep(Duration::from_millis(400));
    let answer = match vm.repl_continue(Some(Duration::ZERO)) {
        Ok(ds_vm::ReplOutcome::Parked(answer)) => answer,
        other => panic!("the pump lands the body: {other:?}"),
    };
    assert_eq!(answer_string(&vm, &answer), "body");
    vm.repl_teardown();
    server.join().expect("the server lands");
}

/// A reactor installed while a bridge twin stands keeps the twin honest: the parking
/// flip turns every table row non-blocking, and a dup shares the socket's open-file
/// description, so the twin's blocking read answers a would-block the moment the flip
/// lands — the twin retries to its configured deadline instead of reporting an early
/// timeout, and the pump stages the late post at the parked call site. Needs a
/// reactor driver and early-returns without one (the bridge tests beside it pin the
/// driverless floor).
#[test]
fn a_reactor_installed_midflight_still_drains_the_standing_twin() {
    if ds_vm::reactor::platform_default().is_none() {
        return; // the midflight install is the reactor's own
    }
    let (peer_listener, peer_addr) = listener();
    let mut vm = bridged_vm(
        vec![
            bind_lid_def(),
            local_addr_def(),
            connect_def(),
            accept_send_child_def(),
            close_lid_def(),
        ],
        Duration::from_secs(20),
    );
    let (lid, _addr) = bind(&mut vm);
    let (conn, mut peer) = connect(&mut vm, &peer_listener, &peer_addr);
    vm.install_dsmod(recv_session(conn))
        .expect("the session module installs");
    // the twin stands, the drive never blocks
    assert_eq!(
        vm.repl_start("repl", "main"),
        Ok(ds_vm::ReplOutcome::WorldParked),
        "the recv parks on the bridge twin"
    );
    // the host installs its readiness driver midflight: the standing twin keeps its
    // bridge answer, and every new wait parks reactor-shaped
    let reactor = ds_vm::reactor::platform_default().expect("a platform readiness driver");
    vm.install_reactor(reactor);
    let nursery = vm.open_root_nursery();
    vm.spawn_fiber_in(nursery, "bridge", "accept_send_child", &[Value::I64(lid)])
        .expect("the accept child spawns");
    // the twin posts while the pump blocks on its wait
    let writer = thread::spawn(move || {
        thread::sleep(Duration::from_millis(150));
        peer.write_all(b"late").expect("the peer writes late");
    });
    let started = Instant::now();
    let answer = match vm.repl_continue(None) {
        Ok(ds_vm::ReplOutcome::Parked(answer)) => answer,
        other => panic!("the pump lands the twin's answer: {other:?}"),
    };
    assert_eq!(answer_string(&vm, &answer), "late");
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "the twin's answer staged inside the bounded poll: {:?}",
        started.elapsed()
    );
    // the close wakes the reactor-shaped accept child: the join answers the
    // closed-listener span
    vm.run("bridge", "close_lid", &[Value::I64(lid)])
        .expect("the close lands");
    let joined = vm.join_nursery(nursery).expect("the join lands");
    match joined {
        ds_vm::JoinOutcome::Joined(answers) => {
            assert_eq!(answers.len(), 1, "one child landed");
            assert!(
                answer_string(&vm, &answers[0]).contains("listener"),
                "the closed-listener span answered: {:?}",
                answer_string(&vm, &answers[0])
            );
        },
        other @ ds_vm::JoinOutcome::Failed(_) => panic!("the join failed: {other:?}"),
    }
    vm.repl_teardown();
    writer.join().expect("the writer lands");
}

/// A VM over `defs` through the scheduler door itself: `driver` names
/// whether the host resolved its readiness driver (`true` on this
/// Linux dev host, `false` the driverless rows the platform cannot
/// reach end-to-end here), `ask` the bridge ask beside it.
fn door_vm(defs: Vec<FunctionDef>, driver: bool, ask: bool, bound: Duration) -> Vm {
    let mut vm = Vm::new(registry(defs));
    vm.capture_output();
    vm.set_net_timeout(bound);
    let resolved = if driver {
        Some(ds_vm::reactor::platform_default().expect("the host resolves its readiness driver"))
    } else {
        None
    };
    vm.install_io_scheduler(resolved, ask);
    vm
}

/// The door's precedence, pinned through the injectable driver seam: the
/// driver takes the door with the ask or without it, the ask claims
/// the door only on a driverless host, and the blocking natives are
/// the floor. The driver rows run only where the host resolves a
/// driver; the driverless rows (`None` through the install seam) pin
/// everywhere.
#[test]
fn the_scheduler_door_pins_the_precedence() {
    let has_driver = ds_vm::reactor::platform_default().is_some();
    let door = |driver: bool, ask: bool| {
        let mut vm = Vm::new(registry(vec![bind_lid_def()]));
        let resolved = if driver {
            Some(
                ds_vm::reactor::platform_default().expect("the host resolves its readiness driver"),
            )
        } else {
            None
        };
        vm.install_io_scheduler(resolved, ask)
    };
    if has_driver {
        assert_eq!(
            door(true, true),
            IoScheduler::Reactor,
            "the driver takes the door, the ask unanswered beside it"
        );
        assert_eq!(door(true, false), IoScheduler::Reactor);
    }
    assert_eq!(
        door(false, true),
        IoScheduler::ThreadpoolBridge,
        "the ask claims the driverless door"
    );
    assert_eq!(
        door(false, false),
        IoScheduler::Blocking,
        "no ask on a driverless host: the blocking floor"
    );
}

/// The ask's witness on the driverless seam: two children park on their
/// recvs and answer inside one wait's wall while the sibling's marker
/// lands early — the bridge serving the shapes, not merely the door's
/// answer.
#[test]
fn the_ask_serves_the_driverless_host_through_the_bridge() {
    let (listener, addr) = listener();
    let mut vm = door_vm(
        vec![connect_def(), recv_child_def(), send_child_def()],
        false,
        true,
        Duration::from_secs(20),
    );
    let wait = Duration::from_millis(400);
    let (conn_a, mut peer_a) = connect(&mut vm, &listener, &addr);
    let (conn_b, mut peer_b) = connect(&mut vm, &listener, &addr);
    let nursery = vm.open_root_nursery();
    // A parks first (spawn order): a pinned executor must serve its wait to the end
    vm.spawn_fiber_in(nursery, "bridge", "recv_child", &[Value::I64(conn_a)])
        .expect("the parked child spawns");
    vm.spawn_fiber_in(nursery, "bridge", "send_child", &[Value::I64(conn_b)])
        .expect("the sending child spawns");
    let started = Instant::now();
    let writer = thread::spawn(move || {
        thread::sleep(wait);
        peer_a.write_all(b"late").expect("the peer writes late");
        peer_a
    });
    let reader = thread::spawn(move || {
        let mut buf = [0; 16];
        let got = peer_b.read(&mut buf).expect("the marker reads");
        (buf[..got].to_vec(), Instant::now())
    });
    let joined = vm.join_nursery(nursery).expect("the join lands");
    match joined {
        ds_vm::JoinOutcome::Joined(answers) => {
            assert_eq!(answers.len(), 2, "both children landed");
            assert_eq!(answer_string(&vm, &answers[0]), "late");
        },
        other @ ds_vm::JoinOutcome::Failed(_) => panic!("the join failed: {other:?}"),
    }
    let (line, marked_at) = reader.join().expect("the marker lands");
    assert_eq!(line, b"bridge");
    assert!(
        marked_at.duration_since(started) < wait / 2,
        "the sibling ran while the park stood ({:?} vs the late write at {wait:?})",
        marked_at.duration_since(started)
    );
    let _ = writer.join().expect("the writer lands");
}

/// The driver takes the door over the ask: the accept parks past the
/// configured bound (the reactor's park carries no wheel entry, where
/// the blocking native and the bridge's own twin both end at the bound)
/// and answers a late dial — the readiness discipline owns every shape,
/// the ask inert beside it. Needs a reactor driver and
/// early-returns without one.
#[test]
fn the_driver_takes_the_door_over_the_ask() {
    if ds_vm::reactor::platform_default().is_none() {
        return; // the past-bound park is the reactor's own
    }
    let bound = Duration::from_millis(600);
    let mut vm = door_vm(
        vec![bind_lid_def(), local_addr_def(), serve_def()],
        true,
        true,
        bound,
    );
    // the VM's own bound listener: the parked accept's subject, the late
    // dial aimed at its address
    let (lid, addr) = bind(&mut vm);
    let dialed_at = Duration::from_millis(1200);
    let dialer = thread::spawn(move || {
        thread::sleep(dialed_at);
        let mut peer = TcpStream::connect(addr).expect("the peer dials late");
        peer.write_all(b"late").expect("the peer writes");
        let mut buf = [0; 16];
        let got = peer.read(&mut buf).expect("the peer reads");
        buf[..got].to_vec()
    });
    let started = Instant::now();
    let answer = vm
        .run("bridge", "serve", &[Value::I64(lid)])
        .expect("the round trip lands");
    assert_eq!(
        answer_string(&vm, &answer),
        "late",
        "the parked accept answered the late dial, not the bound's timeout"
    );
    assert!(
        started.elapsed() >= dialed_at,
        "the park rode past the configured bound ({:?})",
        started.elapsed()
    );
    assert_eq!(dialer.join().expect("the dialer lands"), b"late".to_vec());
}

/// An unknown handle answers the same `net_err` member with the bridge
/// on and off: the offload twin's refusal (the subject that cannot leave
/// its table) floors on `net_other`, the class the reactor path's own
/// unknown-connection failure answers — never `refused`, which names a
/// peer's connection refusal. Both paths answer the same message, too:
/// the unknown-handle floor's own words.
#[test]
fn an_unknown_handle_answers_the_other_floor_on_both_paths() {
    let tag = |bridge: bool| -> u8 {
        let mut vm = if bridge {
            bridged_vm(vec![recv_tag_def()], Duration::from_millis(400))
        } else {
            blocking_vm(vec![recv_tag_def()])
        };
        let staged = vm
            .run("bridge", "recv_tag", &[Value::I64(4242)])
            .expect("the unknown handle answers, never traps");
        let [Value::Tag(tag)] = staged.as_slice() else {
            panic!("the answer is the overlay's tag word, got {staged:?}");
        };
        *tag
    };
    let message = |bridge: bool| -> String {
        let mut vm = if bridge {
            bridged_vm(vec![recv_child_def()], Duration::from_millis(400))
        } else {
            blocking_vm(vec![recv_child_def()])
        };
        let staged = vm
            .run("bridge", "recv_child", &[Value::I64(4242)])
            .expect("the unknown handle answers, never traps");
        answer_string(&vm, &staged)
    };
    let (blocking_tag, blocking_message) = (tag(false), message(false));
    let (bridged_tag, bridged_message) = (tag(true), message(true));
    assert_eq!(
        blocking_tag, PLATFORM_NET_OTHER,
        "the blocking path floors on net_other: {blocking_message}"
    );
    assert_eq!(
        bridged_tag, PLATFORM_NET_OTHER,
        "the bridged path floors on the same member: {bridged_message}"
    );
    assert_eq!(
        bridged_message, blocking_message,
        "both paths name the same floor"
    );
}
