use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    process::{Command, Stdio},
    time::Duration,
};

#[test]
fn explicit_port_conflict_exits_without_replacing_the_listener() {
    let owner = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = owner.local_addr().unwrap().port();
    let result = Command::new(env!("CARGO_BIN_EXE_samewave-mock"))
        .arg(format!("--port={port}"))
        .output()
        .unwrap();
    assert!(!result.status.success());
    assert!(result.stdout.is_empty());
    assert_eq!(owner.local_addr().unwrap().port(), port);
}

fn http(port: u16, method: &str, path: &str) -> String {
    let mut socket = TcpStream::connect(("127.0.0.1", port)).unwrap();
    socket
        .set_read_timeout(Some(Duration::from_secs(3)))
        .unwrap();
    write!(socket,"{method} {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\nContent-Length: 0\r\n\r\n").unwrap();
    let mut reply = String::new();
    socket.read_to_string(&mut reply).unwrap();
    reply
}

#[test]
fn only_stdin_can_publish_and_eof_releases_the_port() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_samewave-mock"))
        .arg("--port=0")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut next =
        || serde_json::from_str::<serde_json::Value>(&lines.next().unwrap().unwrap()).unwrap();
    let port = next()["listening"].as_u64().unwrap() as u16;
    assert!(http(port, "GET", "/api/health").contains("\"protocolVersion\":2"));
    assert!(http(port, "POST", "/api/push").starts_with("HTTP/1.1 404"));
    assert!(http(port, "GET", "/api/clinical-state").contains("\"activities\":[]"));
    let mut stdin = child.stdin.take().unwrap();
    stdin
        .write_all(
            b"{\"type\":\"clinical:scenario\",\"scenario\":\"S04\",\"labVariant\":\"baseline\"}\n",
        )
        .unwrap();
    assert_eq!(next()["accepted"], true);
    assert!(http(port, "GET", "/api/clinical-state").contains("\"labRef\""));
    stdin
        .write_all(b"{\"type\":\"clinical:configure\",\"settings\":{\"privacy\":true}}\n")
        .unwrap();
    assert_eq!(next()["accepted"], true);
    assert!(!http(port, "GET", "/api/clinical-state").contains("\"labRef\""));
    drop(stdin);
    assert!(child.wait().unwrap().success());
    assert!(TcpStream::connect(("127.0.0.1", port)).is_err());
}
