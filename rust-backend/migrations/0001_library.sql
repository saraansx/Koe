CREATE TABLE tracks (
    id         TEXT PRIMARY KEY,
    data       TEXT NOT NULL,
    updated_at INTEGER NOT NULL
);

CREATE TABLE favorites (
    track_id TEXT PRIMARY KEY REFERENCES tracks(id),
    added_at INTEGER NOT NULL
);

CREATE TABLE plays (
    id        INTEGER PRIMARY KEY AUTOINCREMENT,
    track_id  TEXT NOT NULL REFERENCES tracks(id),
    played_at INTEGER NOT NULL
);
CREATE INDEX plays_by_track ON plays(track_id, id);

CREATE TABLE playlists (
    id         INTEGER PRIMARY KEY AUTOINCREMENT,
    name       TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

CREATE TABLE playlist_entries (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    playlist_id INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    track_id    TEXT NOT NULL REFERENCES tracks(id),
    position    INTEGER NOT NULL,
    UNIQUE (playlist_id, position)
);
