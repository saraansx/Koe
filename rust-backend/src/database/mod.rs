//! The listener's own data: favourites, listening history and playlists.

use std::{str::FromStr, time::Duration};

use sqlx::{
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
    SqlitePool,
};

use crate::{
    errors::{AppError, AppResult},
    models::{LocalPlaylist, LocalPlaylistEntry, LocalPlaylistSummary, Track},
};

#[derive(Clone)]
pub struct Library {
    pool: SqlitePool,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Play {
    pub played_at: i64,
    pub track: Track,
}

#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Favorite {
    pub added_at: i64,
    pub track: Track,
}

impl Library {
    pub async fn open(url: &str) -> Result<Self, sqlx::Error> {
        let options = SqliteConnectOptions::from_str(url)?
            .create_if_missing(true)
            .foreign_keys(true)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(Duration::from_secs(5));
        // Each connection to an in-memory database would get its own database.
        let connections = if url.contains(":memory:") { 1 } else { 4 };
        let pool = SqlitePoolOptions::new()
            .max_connections(connections)
            .connect_with(options)
            .await?;
        sqlx::migrate!("./migrations").run(&pool).await?;
        Ok(Self { pool })
    }

    /// Stores the track's metadata, so library views need no upstream calls.
    async fn remember(&self, track: &Track) -> AppResult<()> {
        let data = serde_json::to_string(track).expect("tracks serialize");
        sqlx::query(
            "INSERT INTO tracks (id, data, updated_at) VALUES (?1, ?2, unixepoch())
             ON CONFLICT(id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
        )
        .bind(&track.id)
        .bind(data)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    // ------------------------------------------------------------ favourites

    pub async fn favorites(&self) -> AppResult<Vec<Favorite>> {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT f.added_at, t.data FROM favorites f JOIN tracks t ON t.id = f.track_id
             ORDER BY f.added_at DESC, f.rowid DESC",
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(added_at, data)| {
                Ok(Favorite {
                    added_at,
                    track: decode(&data)?,
                })
            })
            .collect()
    }

    pub async fn is_favorite(&self, track_id: &str) -> AppResult<bool> {
        let found: Option<i64> = sqlx::query_scalar("SELECT 1 FROM favorites WHERE track_id = ?1")
            .bind(track_id)
            .fetch_optional(&self.pool)
            .await?;
        Ok(found.is_some())
    }

    pub async fn add_favorite(&self, track: &Track) -> AppResult<()> {
        self.remember(track).await?;
        sqlx::query(
            "INSERT INTO favorites (track_id, added_at) VALUES (?1, unixepoch())
             ON CONFLICT(track_id) DO NOTHING",
        )
        .bind(&track.id)
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    pub async fn remove_favorite(&self, track_id: &str) -> AppResult<bool> {
        let done = sqlx::query("DELETE FROM favorites WHERE track_id = ?1")
            .bind(track_id)
            .execute(&self.pool)
            .await?;
        Ok(done.rows_affected() > 0)
    }

    // ------------------------------------------------------------ history

    pub async fn record_play(&self, track: &Track) -> AppResult<()> {
        self.remember(track).await?;
        sqlx::query("INSERT INTO plays (track_id, played_at) VALUES (?1, unixepoch())")
            .bind(&track.id)
            .execute(&self.pool)
            .await?;
        Ok(())
    }

    /// Every play, newest first.
    pub async fn history(&self, limit: u32) -> AppResult<Vec<Play>> {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT p.played_at, t.data FROM plays p JOIN tracks t ON t.id = p.track_id
             ORDER BY p.id DESC LIMIT ?1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(played_at, data)| {
                Ok(Play {
                    played_at,
                    track: decode(&data)?,
                })
            })
            .collect()
    }

    /// Distinct tracks by their latest play, newest first.
    pub async fn recent(&self, limit: u32) -> AppResult<Vec<Play>> {
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT p.played_at, t.data
             FROM (SELECT track_id, MAX(id) AS last FROM plays GROUP BY track_id) r
             JOIN plays p ON p.id = r.last
             JOIN tracks t ON t.id = r.track_id
             ORDER BY r.last DESC LIMIT ?1",
        )
        .bind(limit)
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|(played_at, data)| {
                Ok(Play {
                    played_at,
                    track: decode(&data)?,
                })
            })
            .collect()
    }

    pub async fn clear_history(&self) -> AppResult<()> {
        sqlx::query("DELETE FROM plays").execute(&self.pool).await?;
        Ok(())
    }

    // ------------------------------------------------------------ playlists

    pub async fn playlists(&self) -> AppResult<Vec<LocalPlaylistSummary>> {
        Ok(sqlx::query_as(
            "SELECT p.id, p.name, COUNT(e.id) AS track_count
             FROM playlists p LEFT JOIN playlist_entries e ON e.playlist_id = p.id
             GROUP BY p.id ORDER BY p.created_at DESC, p.id DESC",
        )
        .fetch_all(&self.pool)
        .await?)
    }

    pub async fn create_playlist(&self, name: &str) -> AppResult<LocalPlaylistSummary> {
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO playlists (name, created_at) VALUES (?1, unixepoch()) RETURNING id",
        )
        .bind(name)
        .fetch_one(&self.pool)
        .await?;
        Ok(LocalPlaylistSummary {
            id,
            name: name.into(),
            track_count: 0,
        })
    }

    pub async fn playlist(&self, id: i64) -> AppResult<LocalPlaylist> {
        let name: String = sqlx::query_scalar("SELECT name FROM playlists WHERE id = ?1")
            .bind(id)
            .fetch_optional(&self.pool)
            .await?
            .ok_or(AppError::NotFound("Playlist"))?;
        let rows: Vec<(i64, String)> = sqlx::query_as(
            "SELECT e.id, t.data FROM playlist_entries e JOIN tracks t ON t.id = e.track_id
             WHERE e.playlist_id = ?1 ORDER BY e.position",
        )
        .bind(id)
        .fetch_all(&self.pool)
        .await?;
        let entries = rows
            .into_iter()
            .map(|(entry_id, data)| {
                Ok(LocalPlaylistEntry {
                    entry_id,
                    track: decode(&data)?,
                })
            })
            .collect::<AppResult<_>>()?;
        Ok(LocalPlaylist { id, name, entries })
    }

    pub async fn rename_playlist(&self, id: i64, name: &str) -> AppResult<()> {
        let done = sqlx::query("UPDATE playlists SET name = ?2 WHERE id = ?1")
            .bind(id)
            .bind(name)
            .execute(&self.pool)
            .await?;
        found(done.rows_affected(), "Playlist")
    }

    pub async fn delete_playlist(&self, id: i64) -> AppResult<()> {
        let done = sqlx::query("DELETE FROM playlists WHERE id = ?1")
            .bind(id)
            .execute(&self.pool)
            .await?;
        found(done.rows_affected(), "Playlist")
    }

    /// Appends to the end. A track may appear more than once.
    pub async fn add_to_playlist(&self, id: i64, track: &Track) -> AppResult<i64> {
        self.remember(track).await?;
        let mut tx = self.pool.begin().await?;
        let exists: Option<i64> = sqlx::query_scalar("SELECT id FROM playlists WHERE id = ?1")
            .bind(id)
            .fetch_optional(&mut *tx)
            .await?;
        exists.ok_or(AppError::NotFound("Playlist"))?;
        let entry_id: i64 = sqlx::query_scalar(
            "INSERT INTO playlist_entries (playlist_id, track_id, position)
             VALUES (?1, ?2, (SELECT COALESCE(MAX(position), 0) + 1 FROM playlist_entries WHERE playlist_id = ?1))
             RETURNING id",
        )
        .bind(id)
        .bind(&track.id)
        .fetch_one(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(entry_id)
    }

    pub async fn remove_from_playlist(&self, id: i64, entry_id: i64) -> AppResult<()> {
        let done = sqlx::query("DELETE FROM playlist_entries WHERE playlist_id = ?1 AND id = ?2")
            .bind(id)
            .bind(entry_id)
            .execute(&self.pool)
            .await?;
        found(done.rows_affected(), "Playlist entry")
    }
}

fn decode(data: &str) -> AppResult<Track> {
    serde_json::from_str(data).map_err(|e| AppError::Database(format!("stored track: {e}")))
}

fn found(rows: u64, what: &'static str) -> AppResult<()> {
    if rows == 0 {
        Err(AppError::NotFound(what))
    } else {
        Ok(())
    }
}
