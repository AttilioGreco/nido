use crate::{
    Result,
    projects::{self, Layout},
};
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::{UnixListener, UnixStream},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::Duration,
};
fn err(e: impl ToString) -> String {
    e.to_string()
}
fn socket() -> Result<PathBuf> {
    Ok(
        PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").ok_or("XDG_RUNTIME_DIR assente")?)
            .join("nido.sock"),
    )
}
fn request(v: Value) -> Result<Value> {
    let mut stream = UnixStream::connect(socket()?).map_err(|e| format!("nido daemon: {e}"))?;
    writeln!(stream, "{v}").map_err(err)?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(err)?;
    let response: Value = serde_json::from_str(&line).map_err(err)?;
    if let Some(e) = response["error"].as_str() {
        return Err(e.into());
    }
    Ok(response)
}
pub fn open(dir: &Path) -> Result<()> {
    let path = dir.canonicalize().map_err(err)?;
    request(json!({"open":path.to_str().ok_or("Percorso non UTF-8")?}))?;
    Ok(())
}
fn get(key: &str) -> Result<Value> {
    let o = Command::new("mmsg")
        .args(["get", key])
        .output()
        .map_err(err)?;
    if !o.status.success() {
        return Err(err(String::from_utf8_lossy(&o.stderr)));
    }
    serde_json::from_slice(&o.stdout).map_err(err)
}
fn dispatch(cmd: &str) -> Result<()> {
    let o = Command::new("mmsg")
        .args(["dispatch", cmd])
        .output()
        .map_err(err)?;
    if !o.status.success() {
        return Err(format!("MangoWM: {cmd} fallito"));
    }
    Ok(())
}
struct Session {
    dir: PathBuf,
    name: String,
    monitor: String,
    tag: u64,
    pids: Vec<u32>,
}
fn free_tag(tags: &Value, monitor: &str, sessions: &[Session]) -> Result<u64> {
    tags["all_tags"]
        .as_array()
        .and_then(|a| a.iter().find(|o| o["monitor"] == monitor))
        .and_then(|o| o["tags"].as_array())
        .ok_or("Monitor assente")?
        .iter()
        .filter(|t| t["client_count"] == 0)
        .filter_map(|t| t["index"].as_u64())
        .find(|i| {
            (1..=5).contains(i) && !sessions.iter().any(|s| s.monitor == monitor && s.tag == *i)
        })
        .ok_or("Nessun tag libero fra 1 e 5".into())
}
fn launch(l: &Layout, p: &projects::Project, s: &mut Session) -> Result<()> {
    match l {
        Layout::Leaf(id) => {
            let w = &p.windows[id];
            let mut c = if w.terminal {
                let mut c = Command::new("alacritty");
                if !w.argv.is_empty() {
                    c.arg("-e").args(&w.argv);
                }
                c
            } else {
                let mut c = Command::new(&w.argv[0]);
                c.args(&w.argv[1..]);
                c
            };
            let mut child = c
                .current_dir(&p.dir)
                .stdin(Stdio::null())
                .spawn()
                .map_err(|e| format!("{id}: {e}"))?;
            let pid = child.id();
            s.pids.push(pid);
            thread::spawn(move || {
                let _ = child.wait();
            });
            for _ in 0..50 {
                if let Some(client) = get("all-clients")?["clients"]
                    .as_array()
                    .and_then(|a| a.iter().find(|c| c["pid"] == pid))
                {
                    if client["monitor"] != s.monitor
                        || !client["tags"]
                            .as_array()
                            .is_some_and(|a| a.contains(&json!(s.tag)))
                    {
                        let id = client["id"].as_u64().ok_or("ID finestra mancante")?;
                        let status = Command::new("mmsg")
                            .args([
                                "dispatch",
                                &format!("tagcrossmon,{},{}", s.tag, s.monitor),
                                &format!("client,{id}"),
                            ])
                            .status()
                            .map_err(err)?;
                        if !status.success() {
                            return Err("Spostamento fallito".into());
                        }
                    }
                    return Ok(());
                }
                thread::sleep(Duration::from_millis(60));
            }
            Err(format!("{id}: finestra non rilevata entro 3 s"))
        }
        Layout::Split {
            axis,
            first,
            second,
            ..
        } => {
            launch(first, p, s)?;
            dispatch(if axis == "x" {
                "dwindle_split_horizontal"
            } else {
                "dwindle_split_vertical"
            })?;
            launch(second, p, s)
        }
    }
}
fn handle(v: Value, sessions: &mut Vec<Session>) -> Result<Value> {
    let clients = get("all-clients")?;
    let cs = clients["clients"].as_array().ok_or("IPC clients")?;
    sessions.retain(|s| cs.iter().any(|c| s.pids.iter().any(|pid| c["pid"] == *pid)));
    if let Some(dir) = v["open"].as_str() {
        let p = projects::parse(Path::new(dir))?;
        if !p.trusted() {
            return Err(format!(
                "Verifica .workspacerc.toml ed esegui nido allow in {}",
                p.dir.display()
            ));
        }
        if let Some(s) = sessions.iter().find(|s| s.dir == p.dir) {
            dispatch(&format!("viewcrossmon,{},{}", s.tag, s.monitor))?;
        } else {
            let tags = get("all-tags")?;
            let monitor = tags["all_tags"]
                .as_array()
                .and_then(|a| {
                    a.iter()
                        .find(|o| o["monitor"] == "HDMI-A-1")
                        .or_else(|| a.first())
                })
                .and_then(|o| o["monitor"].as_str())
                .ok_or("Monitor assente")?
                .to_owned();
            let tag = free_tag(&tags, &monitor, sessions)?;
            dispatch(&format!("viewcrossmon,{tag},{monitor}"))?;
            let mut s = Session {
                dir: p.dir.clone(),
                name: p.name.clone(),
                monitor,
                tag,
                pids: vec![],
            };
            let result = launch(&p.layout, &p, &mut s);
            sessions.push(s);
            result?;
        }
        return Ok(json!({"ok":true}));
    }
    let focused = cs.iter().find(|c| c["is_focused"] == true);
    let active = sessions
        .iter()
        .find(|s| focused.is_some_and(|c| s.pids.iter().any(|pid| c["pid"] == *pid)));
    Ok(
        json!({"version":1,"active":active.map(|s|json!({"name":s.name,"monitor":s.monitor,"tag":s.tag}))}),
    )
}
pub fn daemon() -> Result<()> {
    let path = socket()?;
    let lock = std::fs::File::create(path.with_extension("lock")).map_err(err)?;
    lock.try_lock().map_err(err)?;
    if path.exists() {
        std::fs::remove_file(&path).map_err(err)?;
    }
    let listener = UnixListener::bind(path).map_err(err)?;
    let mut sessions = vec![];
    for mut stream in listener.incoming().flatten() {
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let mut line = String::new();
        if BufReader::new(&stream).read_line(&mut line).is_err() {
            continue;
        }
        let response = serde_json::from_str(&line)
            .map_err(err)
            .and_then(|v| handle(v, &mut sessions))
            .unwrap_or_else(|e| json!({"error":e}));
        let _ = writeln!(stream, "{response}");
    }
    Ok(())
}
pub fn watch() -> Result<()> {
    let mut last = Value::Null;
    loop {
        let v =
            request(json!({"status":true})).unwrap_or_else(|_| json!({"version":1,"active":null}));
        if last != v {
            println!("{v}");
            last = v;
        }
        thread::sleep(Duration::from_secs(1));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn skips_occupied_and_reserved() {
        let tags = json!({"all_tags":[{"monitor":"test","tags":[{"index":1,"client_count":1},{"index":2,"client_count":0},{"index":6,"client_count":0}]}]});
        assert_eq!(free_tag(&tags, "test", &[]).unwrap(), 2);
        let s = Session {
            dir: ".".into(),
            name: "a".into(),
            monitor: "test".into(),
            tag: 2,
            pids: vec![],
        };
        assert!(free_tag(&tags, "test", &[s]).is_err());
    }
}
