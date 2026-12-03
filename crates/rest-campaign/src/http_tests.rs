use super::{ReadOutcome, split_target};
use tokio::{
    io::AsyncWriteExt,
    net::{TcpListener, TcpStream},
};

#[test]
fn targets_split_into_path_and_query() {
    let (path, query) = split_target("/pages/k/offset?offset=10&limit=5&flag");
    assert_eq!(path, "/pages/k/offset");
    assert_eq!(query.get("offset").map(String::as_str), Some("10"));
    assert_eq!(query.get("flag").map(String::as_str), Some(""));
}

async fn parse(raw: &'static [u8]) -> ReadOutcome {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let client = tokio::spawn(async move {
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all(raw).await.unwrap();
        stream.shutdown().await.unwrap();
    });
    let (stream, _) = listener.accept().await.unwrap();
    let mut connection = super::Connection::new(stream);
    let outcome = connection.read_request().await;
    client.await.unwrap();
    outcome
}

#[tokio::test]
async fn chunked_and_sized_bodies_are_hashed_and_tls_is_refused() {
    let ReadOutcome::Request(sized) =
        parse(b"PUT /upload/k HTTP/1.1\r\nContent-Length: 3\r\n\r\nabc").await
    else {
        panic!("richiesta con Content-Length non letta");
    };
    assert_eq!(sized.body_bytes, 3);
    assert_eq!(
        sized.body_sha256,
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    let ReadOutcome::Request(chunked) = parse(
        b"POST /x HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n2\r\nbc\r\n0\r\n\r\n",
    )
    .await
    else {
        panic!("richiesta chunked non letta");
    };
    assert_eq!(chunked.body_bytes, 3);
    assert_eq!(chunked.body_sha256, sized.body_sha256);
    // Un ClientHello TLS non è HTTP.
    assert!(matches!(
        parse(b"\x16\x03\x01\x02\x00\x01\x00\x01\xfc\x03\x03").await,
        ReadOutcome::Malformed
    ));
}
