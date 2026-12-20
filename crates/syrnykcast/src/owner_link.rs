//! The address the owner opens next on the server's own computer (requirement В-619).
//!
//! Before the owner exists, that is the first-run page with the one-time setup code already in
//! the address, so nobody copies the code by hand: `syrnykcast setup-link` prints it, and the
//! Docker start script opens it in the browser. Once the owner exists, it is the site's settings.
//! Everything comes from the data folder, so the running server is not asked anything.

use crate::config::Config;
use rusqlite::{Connection, OpenFlags};
use std::path::{Path, PathBuf};
use std::time::Duration;
use thiserror::Error;

/// File in the data folder that holds the setup code until the owner is created.
pub const SETUP_FILE: &str = "setup-code";
/// The site's database in the data folder.
const DATABASE: &str = "syrnykcast.db";
/// The running server may be writing; a read waits for it rather than failing.
const BUSY_WAIT: Duration = Duration::from_secs(5);

/// Where the owner goes next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OwnerLink {
    /// No owner yet: the first-run page with the code after `#`, a part of the address that
    /// browsers never send to any server.
    Setup(String),
    /// The owner exists: the site's settings.
    Settings(String),
}

impl OwnerLink {
    /// The address itself.
    #[must_use]
    pub fn address(&self) -> &str {
        match self {
            Self::Setup(address) | Self::Settings(address) => address,
        }
    }
}

/// Why there is no address to give yet.
#[derive(Debug, Error)]
pub enum OwnerLinkError {
    /// The server has not written the code yet.
    #[error(
        "Коду налаштування ще немає: сервер ще не запускався або тільки запускається. Спробуйте за кілька секунд."
    )]
    NotStarted,
    /// The code file exists but cannot be read.
    #[error("не вдалося прочитати {path}: {source}")]
    Read {
        /// The code file.
        path: PathBuf,
        /// What went wrong.
        source: std::io::Error,
    },
    /// The database cannot be read.
    #[error("не вдалося прочитати базу сайту: {0}")]
    Db(#[from] rusqlite::Error),
}

/// Finds the owner's next address from the data folder alone.
///
/// `published_port` is the port this computer reaches the local door on when a container
/// publishes it under another number than its own (`SYRNYKCAST_LOCAL_PORT` in Docker's `.env`).
///
/// # Errors
/// Fails when the server has not started yet or the data folder cannot be read.
pub fn owner_link(
    config: &Config,
    published_port: Option<u16>,
) -> Result<OwnerLink, OwnerLinkError> {
    // The owner's pages live behind the local door; a site that is itself on localhost has none.
    let door = match (config.local_url(), published_port) {
        (Some(_), Some(port)) => format!("http://localhost:{port}"),
        (Some(door), None) => door,
        (None, _) => config.origin(),
    };
    let path = config.data_dir.join(SETUP_FILE);
    match std::fs::read_to_string(&path) {
        Ok(code) => Ok(OwnerLink::Setup(setup_address(&door, &code))),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            if owner_recorded(&config.data_dir)? {
                Ok(OwnerLink::Settings(format!("{door}/admin")))
            } else {
                Err(OwnerLinkError::NotStarted)
            }
        }
        Err(source) => Err(OwnerLinkError::Read { path, source }),
    }
}

/// The first-run page with the code filled in; `setup.js` takes it from the address.
fn setup_address(door: &str, code: &str) -> String {
    format!("{door}/setup#code={}", code.trim())
}

/// True when the database already has an owner. A missing database means a server that never
/// started; it is not created here.
fn owner_recorded(data_dir: &Path) -> Result<bool, rusqlite::Error> {
    let path = data_dir.join(DATABASE);
    if !path.exists() {
        return Ok(false);
    }
    let db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    db.busy_timeout(BUSY_WAIT)?;
    db.query_row(
        "SELECT EXISTS(SELECT 1 FROM person_roles WHERE role_id = 'owner')",
        [],
        |row| row.get(0),
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn site(name: &str, base_url: &str) -> Config {
        let data =
            std::env::temp_dir().join(format!("syrnyk-owner-link-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data).unwrap();
        Config::parse(&format!(
            "base_url = \"{base_url}\"\ndata_dir = \"{}\"\n",
            data.display()
        ))
        .unwrap()
    }

    fn add_database(config: &Config, owner: bool) {
        let db = Connection::open(config.data_dir.join(DATABASE)).unwrap();
        db.execute_batch("CREATE TABLE person_roles (person_id TEXT, role_id TEXT);")
            .unwrap();
        if owner {
            db.execute_batch("INSERT INTO person_roles VALUES ('p1', 'owner');")
                .unwrap();
        }
    }

    #[test]
    fn the_code_travels_after_the_hash_of_the_local_door() {
        let config = site("code", "https://stream.example.ua");
        // The server ends the file with a line break, which stays out of the address.
        std::fs::write(config.data_dir.join(SETUP_FILE), "0a1b2c3d\n").unwrap();
        let link = owner_link(&config, None).unwrap();
        assert_eq!(
            link,
            OwnerLink::Setup("http://localhost:8081/setup#code=0a1b2c3d".into())
        );
        std::fs::remove_dir_all(&config.data_dir).unwrap();
    }

    #[test]
    fn a_container_hands_out_the_port_this_computer_publishes() {
        let config = site("published", "https://stream.example.ua");
        std::fs::write(config.data_dir.join(SETUP_FILE), "abc\n").unwrap();
        assert_eq!(
            owner_link(&config, Some(8082)).unwrap().address(),
            "http://localhost:8082/setup#code=abc",
            "8081 was taken on this computer, so Docker publishes the door on 8082"
        );
        std::fs::remove_dir_all(&config.data_dir).unwrap();
    }

    #[test]
    fn a_site_on_localhost_takes_the_code_on_its_own_address() {
        let config = site("local", "http://localhost:8080");
        std::fs::write(config.data_dir.join(SETUP_FILE), "ff00\n").unwrap();
        assert_eq!(
            owner_link(&config, None).unwrap().address(),
            "http://localhost:8080/setup#code=ff00"
        );
        std::fs::remove_dir_all(&config.data_dir).unwrap();
    }

    #[test]
    fn with_an_owner_the_settings_come_next() {
        let config = site("owner", "https://stream.example.ua");
        add_database(&config, true);
        assert_eq!(
            owner_link(&config, None).unwrap(),
            OwnerLink::Settings("http://localhost:8081/admin".into())
        );
        std::fs::remove_dir_all(&config.data_dir).unwrap();
    }

    #[test]
    fn a_server_that_never_started_is_told_apart_and_left_untouched() {
        let config = site("fresh", "https://stream.example.ua");
        assert!(matches!(
            owner_link(&config, None),
            Err(OwnerLinkError::NotStarted)
        ));
        assert!(
            !config.data_dir.join(DATABASE).exists(),
            "no database is created"
        );
        // A database without an owner and without the code: the server is still starting.
        add_database(&config, false);
        assert!(matches!(
            owner_link(&config, None),
            Err(OwnerLinkError::NotStarted)
        ));
        std::fs::remove_dir_all(&config.data_dir).unwrap();
    }
}
