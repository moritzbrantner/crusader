//! A dedicated Crusader server: one battle over WebTransport, the fields in rotation, bots
//! filling every soldier nobody plays. Configured by environment; `docs/configuration.md` lists
//! the variables.

use crusader_server::serve::{BoxError, ServerConfig, serve};
use crusader_server::settings;

#[tokio::main]
async fn main() -> Result<(), BoxError> {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_secs());
    let config = settings::read(|name| std::env::var(name).ok(), seed)?;
    println!(
        "{}: battle at https://<this host>:{}{}, queries on UDP {}",
        config.name,
        config.port,
        ServerConfig::path(),
        config.query_port()
    );
    let (stop, shutdown) = tokio::sync::mpsc::channel(1);
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            let _ = stop.send(()).await;
        }
    });
    let (ready, listening) =
        std::sync::mpsc::channel::<Result<crusader_server::serve::Ready, String>>();
    tokio::spawn(async move {
        if let Ok(Ok(r)) = tokio::task::spawn_blocking(move || listening.recv()).await
            && let Ok(r) = r
        {
            match r.certificate_hash {
                Some(hash) => println!(
                    "self-signed certificate, SHA-256 {}",
                    hash.iter().map(|b| format!("{b:02x}")).collect::<String>()
                ),
                None => println!("serving with the given certificate"),
            }
        }
    });
    serve(config, shutdown, Some(ready)).await
}
