use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use super::*;

/// A tiny HTTP server answering from `routes` (path prefix → body). Returns its base URL and a
/// log of requested paths.
fn serve(routes: Vec<(&'static str, String)>) -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let log = Arc::new(Mutex::new(Vec::new()));
    let log2 = log.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut line = String::new();
            reader.read_line(&mut line).ok();
            let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
            loop {
                let mut h = String::new();
                if reader.read_line(&mut h).unwrap_or(0) == 0 || h == "\r\n" {
                    break;
                }
            }
            log2.lock().unwrap().push(path.clone());
            let body = routes.iter().find(|(p, _)| path.starts_with(p)).map(|(_, b)| b.clone());
            let (status, body) = match body {
                Some(b) => ("200 OK", b),
                None => ("404 Not Found", "404".into()),
            };
            write!(stream, "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).ok();
        }
    });
    (base, log)
}

const COLLECTIONS: &str = r#"{
  "lucide": {"name":"Lucide","total":2,"author":{"name":"Lucide Contributors","url":"https://lucide.dev"},"license":{"title":"ISC","spdx":"ISC"},"samples":["trash","arrow-right"],"height":24,"category":"UI 24px","palette":false},
  "secret": {"name":"Hidden","total":1,"hidden":true},
  "abc": {"name":"ABC Icons","total":1}
}"#;
const COLLECTION: &str = r#"{"prefix":"lucide","total":2,"title":"Lucide","uncategorized":["trash"],"categories":{"Arrows":["arrow-right"]}}"#;
const ICONS: &str = r#"{"prefix":"lucide","lastModified":1700000000,"width":24,"height":24,"icons":{
  "trash":{"body":"<path d=\"M3 6h18\"/>"},
  "arrow-right":{"body":"<path d=\"M5 12h14\"/>","width":20}
}}"#;

#[test]
fn collections_are_sorted_and_hidden_ones_dropped() {
    let (base, _) = serve(vec![("/collections", COLLECTIONS.into())]);
    let client = Client::new(base, None);
    let list = client.collections().unwrap();
    let names: Vec<_> = list.iter().map(|c| (c.prefix.as_str(), c.name.as_str())).collect();
    assert_eq!(names, vec![("abc", "ABC Icons"), ("lucide", "Lucide")]);
    let lucide = &list[1];
    assert_eq!((lucide.total, lucide.license.title.as_str(), lucide.samples.len()), (2, "ISC", 2));
}

#[test]
fn fetch_set_builds_svgs_and_uses_the_cache() {
    let (base, log) = serve(vec![("/collection?", COLLECTION.into()), ("/lucide.json", ICONS.into())]);
    let cache = tempfile_dir();
    let client = Client::new(base, Some(cache.clone()));
    let calls = AtomicUsize::new(0);
    let set = client.fetch_set("lucide", &mut |_, _| { calls.fetch_add(1, Ordering::Relaxed); }).unwrap();
    assert_eq!(set.version.as_deref(), Some("1700000000"));
    assert_eq!(set.icons.len(), 2);
    let arrow = set.icons.iter().find(|i| i.name == "arrow-right").unwrap();
    assert_eq!(arrow.svg, r#"<svg xmlns="http://www.w3.org/2000/svg" width="20" height="24" viewBox="0 0 20 24"><path d="M5 12h14"/></svg>"#);
    assert_eq!(set.categories.get("arrow-right"), Some(&vec!["Arrows".to_string()]));
    assert!(viyal_svg_ok(&arrow.svg));
    assert!(cache.join("lucide@1700000000.json").exists());
    assert!(calls.load(Ordering::Relaxed) >= 1);

    // Second install: one batch request to learn the stamp, then the cache.
    log.lock().unwrap().clear();
    let again = client.fetch_set("lucide", &mut |_, _| {}).unwrap();
    assert_eq!(again, set);
    std::fs::remove_dir_all(&cache).ok();
}

#[test]
fn unreachable_server_is_an_error_not_a_panic() {
    let client = Client::new("http://127.0.0.1:9", None);
    assert!(matches!(client.collections(), Err(Error::Http(_))));
}

#[test]
fn encoding() {
    assert_eq!(encode("a b/c"), "a%20b%2Fc");
    assert_eq!(encode("mdi-light"), "mdi-light");
}

/// Live check against the real API: `cargo test -p viyal-iconify -- --ignored`.
#[test]
#[ignore]
fn live_lucide() {
    let client = Client::new(DEFAULT_BASE, None);
    let list = client.collections().unwrap();
    assert!(list.iter().any(|c| c.prefix == "lucide"));
    let set = client.fetch_set("lucide", &mut |_, _| {}).unwrap();
    assert!(set.icons.len() > 1000, "{}", set.icons.len());
}

fn tempfile_dir() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("viyal-iconify-test-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn viyal_svg_ok(svg: &str) -> bool {
    svg.starts_with("<svg") && svg.ends_with("</svg>")
}
