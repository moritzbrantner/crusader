//! What the environment sets for the game, read once. `docs/configuration.md` lists the
//! variables; one that cannot be used stops the game with a message that names it.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::LazyLock;

use render_engine::scene::Tonemapping;

pub struct Environment {
    /// Where options, campaign and crash log are kept; `None` where there is no home.
    pub home: Option<PathBuf>,
    /// Where `scripts/fetch-kits.sh` put the kits other games use too.
    pub kits: PathBuf,
    /// The game's own kits, which are in the repository.
    pub own_kits: PathBuf,
    pub print_fps: bool,
    /// The online list a capture of the menu shows instead of the saved one.
    pub servers: Option<Vec<String>>,
    /// Exposure steps added to every field's lighting.
    pub exposure: f32,
    pub tonemapping: Tonemapping,
    pub fog: bool,
}

pub static ENVIRONMENT: LazyLock<Environment> = LazyLock::new(|| {
    read(|name| std::env::var_os(name)).unwrap_or_else(|e| {
        eprintln!("crusader: {e}");
        std::process::exit(2)
    })
});

fn read(variable: impl Fn(&str) -> Option<OsString>) -> Result<Environment, String> {
    let path = |name| variable(name).map(PathBuf::from);
    let text = |name| {
        variable(name)
            .map(|v| {
                v.into_string()
                    .map_err(|v| format!("{name}: {v:?} is not text"))
            })
            .transpose()
    };
    let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    Ok(Environment {
        home: path("CRUSADER_HOME")
            .or_else(|| path("XDG_CONFIG_HOME").map(|d| d.join("crusader")))
            .or_else(|| path("HOME").map(|d| d.join(".config").join("crusader"))),
        kits: path("CRUSADER_KITS").unwrap_or_else(|| repository.join("target/kits")),
        own_kits: repository.join("assets/kits"),
        print_fps: variable("CRUSADER_FPS").is_some(),
        servers: text("CRUSADER_SERVERS")?
            .map(|list| list.split(',').map(str::to_string).collect()),
        exposure: match text("CRUSADER_EV")? {
            None => 0.0,
            Some(v) => v
                .parse()
                .ok()
                .filter(|steps: &f32| steps.is_finite())
                .ok_or_else(|| format!("CRUSADER_EV: {v:?} is not a number of exposure steps"))?,
        },
        tonemapping: match text("CRUSADER_TONEMAP")?.as_deref() {
            None => Tonemapping::TonyMcMapface,
            Some("agx") => Tonemapping::AgX,
            Some("aces") => Tonemapping::AcesFitted,
            Some(v) => return Err(format!("CRUSADER_TONEMAP: {v:?} is neither agx nor aces")),
        },
        fog: variable("CRUSADER_NOFOG").is_none(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(set: &[(&str, &str)]) -> Result<Environment, String> {
        read(|name| {
            set.iter()
                .find(|(n, _)| *n == name)
                .map(|(_, value)| value.into())
        })
    }

    #[test]
    fn nothing_set_draws_as_designed_and_keeps_files_in_the_home_folder() {
        let e = with(&[("HOME", "/home/balian")]).unwrap();
        assert_eq!(e.home, Some("/home/balian/.config/crusader".into()));
        assert!(e.kits.ends_with("target/kits") && e.own_kits.ends_with("assets/kits"));
        assert_eq!(
            with(&[("CRUSADER_KITS", "/k")]).unwrap().kits,
            PathBuf::from("/k")
        );
        assert!(e.fog && !e.print_fps && e.servers.is_none() && e.exposure == 0.0);
        assert_eq!(e.tonemapping, Tonemapping::TonyMcMapface);
        assert_eq!(with(&[]).unwrap().home, None);
    }

    #[test]
    fn the_games_own_folder_goes_before_the_desktops() {
        let mut set = vec![("HOME", "/h"), ("XDG_CONFIG_HOME", "/x")];
        assert_eq!(with(&set).unwrap().home, Some("/x/crusader".into()));
        set.push(("CRUSADER_HOME", "/c"));
        assert_eq!(with(&set).unwrap().home, Some("/c".into()));
    }

    #[test]
    fn a_bad_value_is_refused_by_the_name_of_its_variable() {
        for (name, value) in [
            ("CRUSADER_EV", "bright"),
            ("CRUSADER_EV", "inf"),
            ("CRUSADER_TONEMAP", "filmic"),
        ] {
            let error = with(&[(name, value)]).err().expect(value);
            assert!(error.contains(name), "{name}={value}: {error}");
        }
    }
}
