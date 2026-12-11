use std::thread;

use anyhow::Result;
use smithay_client_toolkit::reexports::calloop::channel::Sender;

pub struct Focus {
    pub class: String,
    pub title: String,
    pub fullscreen: bool,
}

pub enum Event {
    Focus(Focus),
    // fractions of the whole screen area, from the top left
    Cursor(f64, f64),
    Desktop { index: i32, from: i32, count: i32, name: String },
}

const SCRIPT: &str = include_str!("../kwin/focus.qml");
const SCRIPT_NAME: &str = "holy-focus";

struct Service(Sender<Event>);

#[zbus::interface(name = "org.holy.Wallpaper")]
impl Service {
    fn focus(&self, class: String, title: String, fullscreen: bool) {
        let _ = self.0.send(Event::Focus(Focus { class, title, fullscreen }));
    }

    fn cursor(&self, x: f64, y: f64) {
        let _ = self.0.send(Event::Cursor(x, y));
    }

    fn desktop(&self, index: i32, from: i32, count: i32, name: String) {
        let _ = self.0.send(Event::Desktop { index, from, count, name });
    }
}

pub fn spawn(tx: Sender<Event>) -> Result<()> {
    let conn = zbus::block_on(
        zbus::connection::Builder::session()
            .name("org.holy.Wallpaper")
            .serve_at("/org/holy/Wallpaper", Service(tx))
            .build(),
    )?;
    if let Err(e) = zbus::block_on(load_script(&conn)) {
        eprintln!("could not load the KWin focus script: {e}");
    }
    // the connection serves requests on its own threads as long as it lives
    thread::spawn(move || {
        let _conn = conn;
        thread::park();
    });
    Ok(())
}

// the script lives in the binary and is handed to KWin through a file in the runtime dir
async fn load_script(conn: &zbus::Connection) -> Result<()> {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir);
    let path = dir.join("holy-wallpaper-focus.qml");
    std::fs::write(&path, SCRIPT)?;

    let scripting = zbus::Proxy::new(conn, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting").await?;
    let _ = scripting.call_method("unloadScript", &(SCRIPT_NAME,)).await;
    let id: i32 = scripting
        .call_method("loadDeclarativeScript", &(path.to_string_lossy().as_ref(), SCRIPT_NAME))
        .await?
        .body()
        .deserialize()?;
    let script = zbus::Proxy::new(conn, "org.kde.KWin", format!("/Scripting/Script{id}"), "org.kde.kwin.Script").await?;
    script.call_method("run", &()).await?;
    Ok(())
}

pub fn unload() {
    let _ = zbus::block_on(async {
        let conn = zbus::Connection::session().await?;
        let scripting = zbus::Proxy::new(&conn, "org.kde.KWin", "/Scripting", "org.kde.kwin.Scripting").await?;
        scripting.call_method("unloadScript", &(SCRIPT_NAME,)).await?;
        Ok::<_, zbus::Error>(())
    });
}
