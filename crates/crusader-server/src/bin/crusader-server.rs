//! A dedicated Crusader server: one battle over WebTransport, the fields in rotation, bots
//! filling every soldier nobody plays. Configured by environment:
//!
//! | Variable | Default | |
//! | --- | --- | --- |
//! | `CRUSADER_NAME` | `Crusader server` | the name in server lists |
//! | `CRUSADER_PORT` | 4433 | UDP port of the game; queries on the next port |
//! | `CRUSADER_MAPS` | every field | rotation, comma-separated: `hattin,arsuf,acre,montgisard,kerak,jerusalem` |
//! | `CRUSADER_ARMY` | 40 | soldiers per army in the field |
//! | `CRUSADER_DIFFICULTY` | 0.4 | how well the bots fight, 0 to 1 |
//! | `CRUSADER_CERT_PEM`, `CRUSADER_KEY_PEM` | unset | a CA-signed certificate; unset: a self-signed one whose hash clients pin from the query |
//! | `CRUSADER_STATE_DIR` | `./crusader-server` | where a self-signed certificate is written |

use std::env;
use std::path::PathBuf;

use crusader_server::host::Rules;
use crusader_server::serve::{BoxError, Identity, ServerConfig, serve};
use crusader_sim::maps::MapId;

fn setting(name: &str, default: &str) -> String {
    env::var(name).unwrap_or_else(|_| default.to_owned())
}

fn map_of(name: &str) -> Option<MapId> {
    Some(match name.trim().to_lowercase().as_str() {
        "hattin" => MapId::Hattin,
        "arsuf" => MapId::Arsuf,
        "acre" => MapId::Acre,
        "montgisard" => MapId::Montgisard,
        "kerak" => MapId::Kerak,
        "jerusalem" => MapId::Jerusalem,
        _ => return None,
    })
}

#[tokio::main]
async fn main() -> Result<(), BoxError> {
    let port: u16 = setting("CRUSADER_PORT", "4433").parse()?;
    let maps = match env::var("CRUSADER_MAPS") {
        Ok(list) => list
            .split(',')
            .filter(|s| !s.trim().is_empty())
            .map(|s| map_of(s).ok_or_else(|| format!("CRUSADER_MAPS: no field called {s:?}")))
            .collect::<Result<Vec<_>, _>>()?,
        Err(_) => MapId::ALL.to_vec(),
    };
    let rules = Rules {
        maps,
        army_size: setting("CRUSADER_ARMY", "40").parse()?,
        difficulty: setting("CRUSADER_DIFFICULTY", "0.4")
            .parse::<f32>()?
            .clamp(0.0, 1.0),
        seed: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(1),
    };
    let identity = match (env::var("CRUSADER_CERT_PEM"), env::var("CRUSADER_KEY_PEM")) {
        (Ok(certificate), Ok(key)) => Identity::Files {
            certificate: certificate.into(),
            key: key.into(),
        },
        _ => Identity::SelfSigned {
            dir: PathBuf::from(setting("CRUSADER_STATE_DIR", "crusader-server")),
        },
    };
    let config = ServerConfig {
        name: setting("CRUSADER_NAME", "Crusader server"),
        port,
        bind_ip: None,
        rules,
        identity,
    };
    println!(
        "{}: battle at https://<this host>:{port}{}, queries on UDP {}",
        config.name,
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
