use burst::download::Download;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    thread,
};

const SIZE: usize = 2 * 1024 * 1024 + 17;

fn exercise(mode: &'static str) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/file", listener.local_addr().unwrap());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("file");
    std::fs::write(&path, b"old").unwrap();
    let server = thread::spawn(move || {
        let count = match mode {
            "plain" => 1,
            "weak" => 2,
            "redirect" => 10,
            _ => 3,
        };
        for _ in 0..count {
            let (mut stream, _) = listener.accept().unwrap();
            let headers = BufReader::new(&stream)
                .lines()
                .map(Result::unwrap)
                .take_while(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
                .to_lowercase();
            let range = headers
                .lines()
                .find_map(|s| s.strip_prefix("range: bytes="));
            if mode == "redirect" {
                write!(stream, "HTTP/1.1 302 Found\r\nLocation: /file\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                continue;
            }
            if mode == "plain" || range.is_none() {
                write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello"
                )
                .unwrap();
                continue;
            }
            let (start, end) = range.unwrap().split_once('-').unwrap();
            let start = start.parse::<usize>().unwrap();
            let end = end.parse::<usize>().unwrap();
            let tag = match mode {
                "weak" => "W/\"one\"",
                "changed" if end > 0 => "\"two\"",
                _ => "\"one\"",
            };
            if end > 0 {
                assert!(headers.contains("if-range: \"one\""))
            }
            let reported = if mode == "wrong" && end > 0 {
                start + 1
            } else {
                start
            };
            write!(stream,"HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {reported}-{end}/{SIZE}\r\nETag: {tag}\r\nConnection: close\r\n\r\n",end-start+1).unwrap();
            let _ = stream.write_all(&vec![if start == 0 { 1 } else { 2 }; end - start + 1]);
        }
    });
    let result = Download {
        url,
        output_path: path.clone(),
        interface_ips: vec!["127.0.0.1".parse().unwrap()],
    }
    .run();
    server.join().unwrap();
    let data = std::fs::read(path).unwrap();
    match mode {
        "wrong" | "changed" | "redirect" => {
            assert!(result.is_err());
            assert_eq!(data, b"old");
        }
        "plain" | "weak" => {
            assert_eq!(result.unwrap(), 5);
            assert_eq!(data, b"hello");
        }
        _ => {
            assert_eq!(result.unwrap(), SIZE as u64);
            assert!(data[..SIZE - 17].iter().all(|b| *b == 1));
            assert_eq!(data[SIZE - 17..], [2; 17]);
        }
    }
    assert_eq!(dir.path().read_dir().unwrap().count(), 1);
}
#[test]
fn assembles_ranges() {
    exercise("ok")
}
#[test]
fn rejects_changed_version() {
    exercise("changed")
}
#[test]
fn rejects_wrong_range() {
    exercise("wrong")
}
#[test]
fn accepts_non_range_server() {
    exercise("plain")
}
#[test]
fn weak_validator_falls_back() {
    exercise("weak")
}

#[test]
fn redirect_limit_preserves_existing_file() {
    exercise("redirect")
}
