use crdt_formula_grid::adapters::filestore::FileStore;
use crdt_formula_grid::adapters::tcp::TcpTransport;
use crdt_formula_grid::app::replica::Replica;
use crdt_formula_grid::domain::cell::CellId;
use crdt_formula_grid::domain::sheet::Value;
use crdt_formula_grid::ports::{OpStore, Transport};
use std::io::Write;
use std::net::{TcpListener, TcpStream};
use std::time::{Duration, Instant};

fn tmp(name: &str) -> std::path::PathBuf {
    let p = std::env::temp_dir().join(format!("c9grid-{}-{name}", std::process::id()));
    let _ = std::fs::remove_file(&p);
    p
}

#[test]
fn two_replicas_converge_over_tcp() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = l.local_addr().unwrap();
    let a = TcpStream::connect(addr).unwrap();
    let (b, _) = l.accept().unwrap();
    let mut ra = Replica::open(
        1,
        TcpTransport::new(a).unwrap(),
        FileStore::open(tmp("a")).unwrap(),
    )
    .unwrap();
    let mut rb = Replica::open(
        2,
        TcpTransport::new(b).unwrap(),
        FileStore::open(tmp("b")).unwrap(),
    )
    .unwrap();
    let a1 = CellId::parse("A1").unwrap();
    let b1 = CellId::parse("B1").unwrap();
    ra.write(a1, "=B1+1").unwrap();
    rb.write(b1, "=A1+1").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    while (ra.state().get(b1).is_none() || rb.state().get(a1).is_none())
        && Instant::now() < deadline
    {
        ra.sync().unwrap();
        rb.sync().unwrap();
        std::thread::sleep(Duration::from_millis(5));
    }
    let (sa, sb) = (ra.sheet(), rb.sheet());
    assert_eq!(sa, sb);
    assert_eq!(sa.quarantine_log, vec![b1]);
    assert!(matches!(sa.value(a1), Some(Value::Err(_))));
}

#[test]
fn tcp_rejects_garbage_line() {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut a = TcpStream::connect(l.local_addr().unwrap()).unwrap();
    let (b, _) = l.accept().unwrap();
    let mut t = TcpTransport::new(b).unwrap();
    a.write_all(b"{no es json}\n").unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        match t.poll() {
            Err(e) => {
                assert!(e.0.contains("inválida"));
                break;
            }
            Ok(v) => assert!(v.is_empty()),
        }
        assert!(Instant::now() < deadline, "no llegó el error");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn filestore_survives_torn_tail_but_not_middle_corruption() {
    let p = tmp("torn");
    {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let a = TcpStream::connect(l.local_addr().unwrap()).unwrap();
        let _b = l.accept().unwrap();
        let mut r = Replica::open(
            7,
            TcpTransport::new(a).unwrap(),
            FileStore::open(&p).unwrap(),
        )
        .unwrap();
        r.write(CellId::parse("C3").unwrap(), "5").unwrap();
        r.write(CellId::parse("C4").unwrap(), "=C3*3").unwrap();
    }
    std::fs::OpenOptions::new()
        .append(true)
        .open(&p)
        .unwrap()
        .write_all(b"{\"Set\":{\"cel")
        .unwrap();
    let store = FileStore::open(&p).unwrap();
    assert_eq!(store.load().unwrap().len(), 2);

    let bad = tmp("mid");
    std::fs::write(&bad, b"basura\n{\"Set\":{}}\n").unwrap();
    assert!(FileStore::open(&bad).unwrap().load().is_err());
}
