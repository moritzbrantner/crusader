//! The dedicated server's settings, read from the environment once at the start. Every variable,
//! its default and what it takes is listed in `docs/configuration.md`; one that cannot be used
//! stops the server with a message that names it.

use std::fmt::Display;
use std::net::IpAddr;
use std::path::PathBuf;
use std::str::FromStr;

use crusader_sim::maps::{Hour, MapId};

use crate::host::{ARMY_SIZES, Rules};
use crate::query::GAME_PORT;
use crate::serve::{Identity, ServerConfig};

/// The settings `variable` answers for, the defaults for those it has none for. `seed` is the
/// first battle's.
pub fn read(variable: impl Fn(&str) -> Option<String>, seed: u64) -> Result<ServerConfig, String> {
    let defaults = Rules::default();
    let port = parsed(&variable, "CRUSADER_PORT")?.unwrap_or(GAME_PORT);
    // Queries are answered on the next port, so there must be one.
    if !(1..u16::MAX).contains(&port) {
        return Err(format!("CRUSADER_PORT: {port} is not between 1 and 65534"));
    }
    let army_size = parsed(&variable, "CRUSADER_ARMY")?.unwrap_or(defaults.army_size);
    if !ARMY_SIZES.contains(&army_size) {
        return Err(format!(
            "CRUSADER_ARMY: {army_size} is not between {} and {}",
            ARMY_SIZES.start(),
            ARMY_SIZES.end()
        ));
    }
    let difficulty: f32 = parsed(&variable, "CRUSADER_DIFFICULTY")?.unwrap_or(defaults.difficulty);
    if difficulty.is_nan() {
        return Err("CRUSADER_DIFFICULTY: not a number from 0 to 1".into());
    }
    Ok(ServerConfig {
        name: variable("CRUSADER_NAME").unwrap_or_else(|| "Crusader server".into()),
        port,
        bind_ip: parsed::<IpAddr>(&variable, "CRUSADER_BIND")?,
        rules: Rules {
            maps: match variable("CRUSADER_MAPS") {
                Some(list) => fields(&list)?,
                None => defaults.maps,
            },
            army_size,
            difficulty: difficulty.clamp(0.0, 1.0),
            seed,
            hour: match variable("CRUSADER_HOUR") {
                Some(name) => Hour::named(&name)
                    .ok_or_else(|| format!("CRUSADER_HOUR: no hour called {name:?}"))?,
                None => defaults.hour,
            },
        },
        identity: match (variable("CRUSADER_CERT_PEM"), variable("CRUSADER_KEY_PEM")) {
            (Some(certificate), Some(key)) => Identity::Files {
                certificate: certificate.into(),
                key: key.into(),
            },
            (None, None) => Identity::SelfSigned {
                dir: variable("CRUSADER_STATE_DIR")
                    .map_or_else(|| PathBuf::from("crusader-server"), PathBuf::from),
            },
            _ => {
                return Err(
                    "CRUSADER_CERT_PEM and CRUSADER_KEY_PEM: set both, or neither for a \
                     self-signed certificate"
                        .into(),
                );
            }
        },
    })
}

fn parsed<T: FromStr<Err: Display>>(
    variable: impl Fn(&str) -> Option<String>,
    name: &str,
) -> Result<Option<T>, String> {
    variable(name)
        .map(|value| {
            value
                .parse()
                .map_err(|e| format!("{name}: {value:?} cannot be used: {e}"))
        })
        .transpose()
}

fn fields(list: &str) -> Result<Vec<MapId>, String> {
    let maps = list
        .split(',')
        .filter(|name| !name.trim().is_empty())
        .map(|name| {
            MapId::named(name).ok_or_else(|| format!("CRUSADER_MAPS: no field called {name:?}"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    if maps.is_empty() {
        return Err("CRUSADER_MAPS: no field to fight on".into());
    }
    Ok(maps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(set: &[(&str, &str)]) -> Result<ServerConfig, String> {
        read(
            |name| {
                set.iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, value)| value.to_string())
            },
            7,
        )
    }

    #[test]
    fn nothing_set_serves_every_field_with_a_certificate_of_its_own() {
        let config = with(&[]).unwrap();
        assert_eq!(config.name, "Crusader server");
        assert_eq!((config.port, config.query_port()), (4433, 4434));
        assert_eq!(config.bind_ip, None);
        assert_eq!(
            config.rules,
            Rules {
                seed: 7,
                ..Rules::default()
            }
        );
        assert!(
            matches!(config.identity, Identity::SelfSigned { dir } if dir.as_os_str() == "crusader-server")
        );
    }

    #[test]
    fn every_setting_is_heard() {
        let config = with(&[
            ("CRUSADER_NAME", "Outremer"),
            ("CRUSADER_PORT", "5000"),
            ("CRUSADER_BIND", "::1"),
            ("CRUSADER_MAPS", "acre, Beirut,"),
            ("CRUSADER_HOUR", "night"),
            ("CRUSADER_ARMY", "60"),
            ("CRUSADER_DIFFICULTY", "1.5"),
            ("CRUSADER_CERT_PEM", "a.pem"),
            ("CRUSADER_KEY_PEM", "b.pem"),
        ])
        .unwrap();
        assert_eq!(config.name, "Outremer");
        assert_eq!(config.port, 5000);
        assert_eq!(config.bind_ip, Some("::1".parse().unwrap()));
        assert_eq!(
            config.rules,
            Rules {
                maps: vec![MapId::Acre, MapId::Beirut],
                army_size: 60,
                difficulty: 1.0,
                seed: 7,
                hour: Hour::Night,
            }
        );
        assert!(
            matches!(config.identity, Identity::Files { certificate, key }
                if certificate.as_os_str() == "a.pem" && key.as_os_str() == "b.pem")
        );
    }

    #[test]
    fn a_bad_value_is_refused_by_the_name_of_its_variable() {
        for (name, value) in [
            ("CRUSADER_PORT", "gate"),
            ("CRUSADER_PORT", "0"),
            ("CRUSADER_PORT", "65535"),
            ("CRUSADER_BIND", "localhost"),
            ("CRUSADER_MAPS", "acre,rome"),
            ("CRUSADER_MAPS", " , "),
            ("CRUSADER_HOUR", "tea"),
            ("CRUSADER_ARMY", "1"),
            ("CRUSADER_ARMY", "201"),
            ("CRUSADER_DIFFICULTY", "hard"),
            ("CRUSADER_DIFFICULTY", "NaN"),
            ("CRUSADER_CERT_PEM", "a.pem"),
            ("CRUSADER_KEY_PEM", "b.pem"),
        ] {
            let error = with(&[(name, value)]).expect_err(value);
            assert!(error.contains(name), "{name}={value}: {error}");
        }
    }
}
