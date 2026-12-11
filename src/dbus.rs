use std::thread;

use anyhow::Result;
use smithay_client_toolkit::reexports::calloop::channel::Sender;

pub struct Focus {
    pub class: String,
    pub title: String,
}

struct Service(Sender<Focus>);

#[zbus::interface(name = "org.holy.Wallpaper")]
impl Service {
    fn focus(&self, class: String, title: String) {
        let _ = self.0.send(Focus { class, title });
    }
}

pub fn spawn(tx: Sender<Focus>) -> Result<()> {
    let conn = zbus::block_on(
        zbus::connection::Builder::session()
            .name("org.holy.Wallpaper")
            .serve_at("/org/holy/Wallpaper", Service(tx))
            .build(),
    )?;
    // the connection serves requests on its own threads as long as it lives
    thread::spawn(move || {
        let _conn = conn;
        thread::park();
    });
    Ok(())
}
