// A loopback stand-in for github.com and api.github.com, which rockup reaches
// through ROCKUP_RELEASE_SERVER. Compiled by rockup/tests/releases.rs and
// scripts/tests/release.sh; std only, so plain rustc builds it.
//
// Usage: release_server STATE ASSETS TAG
// Prints its origin (`http://127.0.0.1:PORT`) on the first stdout line, then
// serves until killed:
// - the releases API page 1 from STATE/releases.json;
// - `releases/latest` as a redirect to `releases/tag/TAG`;
// - `releases/download/TAG/NAME` from ASSETS/NAME.
// Each request line is appended to STATE/requests. While STATE/offline
// exists, every request fails with 404.
use std::{
    env, fs,
    io::{self, BufRead, BufReader, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

struct Server {
    state: PathBuf,
    assets: PathBuf,
    tag: String,
    origin: String,
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [state, assets, tag] = args.as_slice() else {
        eprintln!("Usage: release_server STATE ASSETS TAG");
        std::process::exit(2);
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let server = Arc::new(Server {
        state: state.into(),
        assets: assets.into(),
        tag: tag.clone(),
        origin: format!("http://{}", listener.local_addr().unwrap()),
    });
    println!("{}", server.origin);
    io::stdout().flush().unwrap();
    for stream in listener.incoming().flatten() {
        let server = server.clone();
        thread::spawn(move || {
            let _ = server.serve(stream);
        });
    }
}

impl Server {
    fn serve(&self, mut stream: TcpStream) -> io::Result<()> {
        let mut reader = BufReader::new(stream.try_clone()?);
        let mut request = String::new();
        reader.read_line(&mut request)?;
        loop {
            let mut header = String::new();
            if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
                break;
            }
        }
        let request = request.trim_end();
        let mut log = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.state.join("requests"))?;
        writeln!(log, "{request}")?;
        let path = request.split(' ').nth(1).unwrap_or_default();

        let releases = "/Rock-lang-org/Rock/releases";
        let download = format!("{releases}/download/{}/", self.tag);
        let (status, location, body) = if self.state.join("offline").exists() {
            (404, None, None)
        } else if path == "/repos/Rock-lang-org/Rock/releases?per_page=100&page=1" {
            (200, None, read(&self.state.join("releases.json")))
        } else if path == format!("{releases}/latest") {
            let location = format!("{}{releases}/tag/{}", self.origin, self.tag);
            (302, Some(location), Some(Vec::new()))
        } else if let Some(name) = path
            .strip_prefix(&download)
            .filter(|name| !name.contains(['/', '\\']) && !name.starts_with('.'))
        {
            (200, None, read(&self.assets.join(name)))
        } else {
            (404, None, None)
        };
        let (status, body) = match body {
            Some(body) => (status, body),
            None => (404, Vec::new()),
        };
        write!(stream, "HTTP/1.1 {status} Fixture\r\nConnection: close\r\n")?;
        if let Some(location) = location {
            write!(stream, "Location: {location}\r\n")?;
        }
        write!(stream, "Content-Length: {}\r\n\r\n", body.len())?;
        stream.write_all(&body)?;
        stream.flush()
    }
}

fn read(path: &Path) -> Option<Vec<u8>> {
    fs::read(path).ok()
}
