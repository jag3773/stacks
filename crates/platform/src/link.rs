use std::{
    collections::hash_map::RandomState,
    fs,
    hash::{BuildHasher, Hasher},
    io::{self, BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::Duration,
};

use serde_json::{Value, json};

use super::{
    config::{self, File},
    signal::Signal,
};

type Answer = Result<(), String>;

pub struct Asked {
    pub path: PathBuf,
    pub answer: mpsc::Sender<Answer>,
}

const NOT_OPEN: &str = "Stacks is not open: start it to see the file";

fn door() -> PathBuf {
    config::path(File::Agent)
}

pub fn open(asked: Arc<Mutex<Vec<Asked>>>, signal: Arc<Signal>) -> io::Result<()> {
    open_at(&door(), asked, signal)
}

fn open_at(file: &Path, asked: Arc<Mutex<Vec<Asked>>>, signal: Arc<Signal>) -> io::Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let secret = secret();
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    writeln!(options.open(file)?, "{} {secret}", listener.local_addr()?.port())?;
    thread::Builder::new().name("agent door".into()).spawn(move || {
        for stream in listener.incoming().flatten() {
            if let Err(e) = serve(stream, &secret, &asked, &signal) {
                eprintln!("stacks: agent door: {e}");
            }
        }
    })?;
    Ok(())
}

fn secret() -> String {
    (0..2).map(|_| format!("{:016x}", RandomState::new().build_hasher().finish())).collect()
}

fn serve(mut stream: TcpStream, secret: &str, asked: &Mutex<Vec<Asked>>, signal: &Signal) -> io::Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut line = String::new();
    BufReader::new((&stream).take(64 * 1024)).read_line(&mut line)?;
    let answer = match request(&line, secret) {
        Err(e) => Err(e),
        Ok(path) => {
            let (answer, wait) = mpsc::channel();
            asked.lock().unwrap_or_else(|e| e.into_inner()).push(Asked { path, answer });
            signal.raise();
            wait.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| Err("Stacks did not answer".into()))
        }
    };
    let reply = match answer {
        Ok(()) => json!({"ok": true}),
        Err(e) => json!({"error": e}),
    };
    writeln!(stream, "{reply}")
}

fn request(line: &str, secret: &str) -> Result<PathBuf, String> {
    let value: Value = serde_json::from_str(line).map_err(|_| "not a request".to_string())?;
    if value["secret"].as_str() != Some(secret) {
        return Err("wrong secret".into());
    }
    value["show"].as_str().map(PathBuf::from).ok_or_else(|| "nothing to show".into())
}

pub fn show(path: &Path) -> Answer {
    show_at(&door(), path)
}

fn show_at(file: &Path, path: &Path) -> Answer {
    let text = fs::read_to_string(file).map_err(|_| NOT_OPEN.to_string())?;
    let (port, secret) = text.trim().split_once(' ').ok_or(NOT_OPEN)?;
    let port: u16 = port.parse().map_err(|_| NOT_OPEN.to_string())?;
    let address = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut stream = TcpStream::connect_timeout(&address, Duration::from_secs(1)).map_err(|_| NOT_OPEN.to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(6))).map_err(|e| e.to_string())?;
    writeln!(stream, "{}", json!({"secret": secret, "show": path})).map_err(|_| NOT_OPEN.to_string())?;
    let mut line = String::new();
    BufReader::new(&stream).read_line(&mut line).map_err(|_| "Stacks did not answer".to_string())?;
    let reply: Value = serde_json::from_str(&line).map_err(|_| NOT_OPEN.to_string())?;
    match reply["error"].as_str() {
        Some(error) => Err(error.to_string()),
        None if reply["ok"] == true => Ok(()),
        None => Err(NOT_OPEN.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scratch::TempDir;

    fn window(dir: &Path, answer: fn(&Path) -> Answer) -> PathBuf {
        let file = dir.join("stacks/agent");
        let (asked, signal) = (Arc::new(Mutex::new(Vec::<Asked>::new())), Arc::new(Signal::default()));
        open_at(&file, asked.clone(), signal.clone()).unwrap();
        thread::spawn(move || {
            loop {
                if signal.take() {
                    for ask in asked.lock().unwrap_or_else(|e| e.into_inner()).drain(..) {
                        let _ = ask.answer.send(answer(&ask.path));
                    }
                }
                thread::sleep(Duration::from_millis(5));
            }
        });
        file
    }

    #[test]
    fn the_window_answers_through_the_door() {
        let dir = TempDir::new("link");
        let file = window(&dir.join("a"), |path| {
            if path.ends_with("Note é.md") { Ok(()) } else { Err(format!("no file {}", path.display())) }
        });
        assert_eq!(show_at(&file, Path::new("/vault/Note é.md")), Ok(()));
        assert_eq!(show_at(&file, Path::new("/vault/Other.md")), Err("no file /vault/Other.md".into()));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600,
                "the secret is the user's alone"
            );
        }

        let port = fs::read_to_string(&file).unwrap().split(' ').next().unwrap().parse::<u16>().unwrap();
        let ask = |line: &[u8]| {
            let mut stream = TcpStream::connect((Ipv4Addr::LOCALHOST, port)).unwrap();
            stream.write_all(line).unwrap();
            stream.shutdown(std::net::Shutdown::Write).unwrap();
            let mut reply = String::new();
            stream.read_to_string(&mut reply).unwrap();
            reply
        };
        assert!(ask(b"{\"secret\":\"guess\",\"show\":\"/etc/passwd\"}\n").contains("wrong secret"));
        assert!(ask(b"{not json\n").contains("not a request"));
        assert!(ask(b"").contains("not a request"));
        assert_eq!(show_at(&file, Path::new("/vault/Note é.md")), Ok(()));

        assert_eq!(show_at(&dir.join("none"), Path::new("/x.md")), Err(NOT_OPEN.into()));
        let stale = dir.join("stale");
        let port = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
        fs::write(&stale, format!("{port} secret")).unwrap();
        assert_eq!(show_at(&stale, Path::new("/x.md")), Err(NOT_OPEN.into()));
        for bad in ["", "garbage", "99999999 s"] {
            fs::write(&stale, bad).unwrap();
            assert_eq!(show_at(&stale, Path::new("/x.md")), Err(NOT_OPEN.into()), "{bad:?}");
        }
        assert_ne!(secret(), secret());
    }
}
