//! Transactional local organization, independent of the inherited engine.
use rusqlite::{Connection, Result, params};
use std::path::Path;

pub struct Store(Connection);
#[derive(Debug, PartialEq)]
pub struct Tab {
    pub id: i64,
    pub space: i64,
    pub title: String,
    pub url: String,
    pub pinned: bool,
}
impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::initialize(Connection::open(path)?)
    }
    pub fn memory() -> Result<Self> {
        Self::initialize(Connection::open_in_memory()?)
    }
    fn initialize(connection: Connection) -> Result<Self> {
        let version: i64 = connection.query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if version > 1 {
            return Err(rusqlite::Error::InvalidParameterName(
                "banco de versão mais recente".into(),
            ));
        }
        connection.execute_batch("PRAGMA foreign_keys=ON;
            BEGIN IMMEDIATE;
            CREATE TABLE IF NOT EXISTS spaces(id INTEGER PRIMARY KEY, name TEXT NOT NULL);
            INSERT OR IGNORE INTO spaces VALUES(1,'Geral');
            CREATE TABLE IF NOT EXISTS tabs(id INTEGER PRIMARY KEY,space INTEGER NOT NULL REFERENCES spaces(id),title TEXT NOT NULL,url TEXT NOT NULL,pinned INTEGER NOT NULL DEFAULT 0);
            PRAGMA user_version=1;
            COMMIT;")?;
        Ok(Self(connection))
    }
    pub fn add_space(&self, name: &str) -> Result<i64> {
        if name.trim().is_empty() {
            return Err(rusqlite::Error::InvalidParameterName("nome vazio".into()));
        }
        self.0.execute("INSERT INTO spaces(name) VALUES(?1)", [name.trim()])?;
        Ok(self.0.last_insert_rowid())
    }
    pub fn spaces(&self) -> Result<Vec<(i64, String)>> {
        self.0
            .prepare("SELECT id,name FROM spaces ORDER BY id")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect()
    }
    pub fn add_tab(&self, space: i64, url: &str) -> Result<i64> {
        self.0.execute(
            "INSERT INTO tabs(space,title,url) VALUES(?1,'Nova aba',?2)",
            params![space, url],
        )?;
        Ok(self.0.last_insert_rowid())
    }
    pub fn tabs(&self, space: i64) -> Result<Vec<Tab>> {
        self.0
            .prepare("SELECT id,space,title,url,pinned FROM tabs WHERE space=?1 ORDER BY pinned DESC,id")?
            .query_map([space], |r| {
                Ok(Tab {
                    id: r.get(0)?,
                    space: r.get(1)?,
                    title: r.get(2)?,
                    url: r.get(3)?,
                    pinned: r.get(4)?,
                })
            })?
            .collect()
    }
    pub fn delete_space(&mut self, id: i64) -> Result<()> {
        if id == 1 {
            return Err(rusqlite::Error::InvalidParameterName(
                "Geral não pode ser excluído".into(),
            ));
        }
        let tx = self.0.transaction()?;
        tx.execute("UPDATE tabs SET space=1 WHERE space=?1", [id])?;
        tx.execute("DELETE FROM spaces WHERE id=?1", [id])?;
        tx.commit()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deleting_space_preserves_tabs_in_general() {
        let mut store = Store::memory().unwrap();
        let space = store.add_space("Trabalho").unwrap();
        let id = store.add_tab(space, "https://example.com/").unwrap();
        store.delete_space(space).unwrap();
        assert_eq!(store.tabs(1).unwrap()[0].id, id);
        assert!(store.delete_space(1).is_err());
    }
    #[test]
    fn reopening_preserves_spaces_and_urls() {
        let path = std::env::temp_dir().join(format!(
            "kyo-store-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        {
            let store = Store::open(&path).unwrap();
            let space = store.add_space("Estudo").unwrap();
            store.add_tab(space, "https://example.com/").unwrap();
        }
        {
            let store = Store::open(&path).unwrap();
            assert_eq!(store.tabs(2).unwrap()[0].url, "https://example.com/");
        }
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn foreign_keys_reject_orphan_tabs() {
        let store = Store::memory().unwrap();
        assert!(store.add_tab(999, "about:blank").is_err());
        assert_eq!(store.spaces().unwrap(), vec![(1, "Geral".into())]);
    }
}
