mod apps;
mod projects;
mod session;
mod ui;
use std::path::Path;
type Result<T> = std::result::Result<T, String>;
pub struct Item {
    name: String,
    detail: String,
    layout: Option<projects::Layout>,
}

fn run() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => println!("nido {}", env!("CARGO_PKG_VERSION")),
        Some("--help" | "-h") => println!(
            "nido apps | projects | list | allow [DIR] | open [DIR] | daemon | watch --json | --version"
        ),
        Some("apps") => {
            let apps = apps::discover();
            let items = apps
                .iter()
                .map(|a| Item {
                    name: a.name.clone(),
                    detail: a.detail.clone(),
                    layout: None,
                })
                .collect();
            if let Some(i) = ui::choose(false, items)? {
                apps[i].launch()?;
            }
        }
        Some("projects") => {
            let projects = projects::discover();
            let items = projects
                .iter()
                .map(|p| Item {
                    name: p.name.clone(),
                    detail: format!(
                        "{}{}",
                        if p.trusted() {
                            ""
                        } else {
                            "Da autorizzare · "
                        },
                        p.dir.display()
                    ),
                    layout: Some(p.layout.clone()),
                })
                .collect();
            if let Some(i) = ui::choose(true, items)? {
                session::open(&projects[i].dir)?;
            }
        }
        Some("list") => {
            for p in projects::discover() {
                println!("{}\t{}\t{}", p.name, p.dir.display(), p.trusted())
            }
        }
        Some("allow") => projects::allow(Path::new(args.get(1).map_or(".", String::as_str)))?,
        Some("open") => session::open(Path::new(args.get(1).map_or(".", String::as_str)))?,
        Some("daemon") => session::daemon()?,
        Some("watch") => session::watch()?,
        _ => {
            return Err(
                "nido apps | projects | list | allow [DIR] | open [DIR] | daemon | watch --json"
                    .into(),
            );
        }
    }
    Ok(())
}
fn main() {
    if let Err(err) = run() {
        eprintln!("Nido: {err}");
        if matches!(
            std::env::args().nth(1).as_deref(),
            Some("projects" | "apps")
        ) {
            let _ = std::process::Command::new("notify-send")
                .args(["Nido", &err])
                .status();
        }
        std::process::exit(1)
    }
}
