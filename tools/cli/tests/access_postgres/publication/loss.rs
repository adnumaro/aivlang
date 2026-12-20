//! A one-request TCP relay. Only the test observer sees the host's reply.
use serde_json::Value;
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    time::Duration,
};

pub(super) fn request(address: &str, token: &str, body: &Value) -> String {
    let body = body.to_string();
    format!(
        "POST / HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\n\
         Content-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    )
}

pub(super) fn after_commit(address: &str, token: &str, body: &Value) -> Value {
    let host: SocketAddr = address.parse().unwrap();
    assert!(host.ip().is_loopback());
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (mut relay, peer) = listener.accept().unwrap();
    assert_eq!(peer, client.local_addr().unwrap());
    drop(listener);
    let timeout = Duration::from_secs(8);
    let mut upstream = TcpStream::connect_timeout(&host, timeout).unwrap();
    for socket in [&client, &relay, &upstream] {
        socket.set_read_timeout(Some(timeout)).unwrap();
        socket.set_write_timeout(Some(timeout)).unwrap();
    }

    // Keep the original authority. Forward exactly the bytes from the client.
    let request = request(address, token, body);
    client.write_all(request.as_bytes()).unwrap();
    let mut received = vec![0; request.len()];
    relay.read_exact(&mut received).unwrap();
    assert!(received == request.as_bytes(), "relay request mismatch");
    upstream.write_all(&received).unwrap();

    // The host sends its receipt only after the database transaction returns.
    let mut reply = String::new();
    upstream.read_to_string(&mut reply).unwrap();
    assert!(!reply.contains(token) && !reply.contains(crate::PRIVATE));
    let (headers, payload) = reply.split_once("\r\n\r\n").expect("missing HTTP envelope");
    assert!(headers.starts_with("HTTP/1.1 200 OK\r\n"));
    let length = headers
        .lines()
        .find_map(|line| line.strip_prefix("Content-Length: "))
        .expect("missing response length");
    assert_eq!(length.parse::<usize>().unwrap(), payload.len());

    // Cut the downstream connection without forwarding even a status line.
    drop(relay);
    assert_eq!(client.read(&mut [0]).unwrap(), 0, "client received a reply");
    serde_json::from_str(payload).unwrap()
}
