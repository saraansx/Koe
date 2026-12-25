# Koe backend

A standalone Rust server that gives the Koe frontend its music: search,
track/album/artist/playlist metadata, audio streaming, lyrics, and a local
library (Liked Songs, listening history, playlists). It needs no account and no API key.

It was written with [Noize](https://github.com/anandssm/noize) as a technical
reference. Noize itself is not used at runtime and no Dart or Flutter is involved.

## Run

Requires Rust 1.85+.

```bash
cd rust-backend
cp .env.example .env      # optional, every setting has a default
cargo run --release
```

It listens on `http://127.0.0.1:8787`. Then, from the repository root, start the app:

```bash
npm install
npm run tauri dev         # desktop app, or `npm run dev` for the browser at :1420
```

`npm run backend` starts the backend from the repository root.

## API

All errors look like `{"error": {"code": "...", "message": "..."}}`.

| Method | Path | Notes |
|---|---|---|
| GET | `/api/health` | |
| GET | `/api/search?q=&type=all\|songs\|artists\|albums\|playlists&cursor=` | `nextCursor` pages songs, albums and playlists |
| GET | `/api/home` | anonymous home shelves |
| GET | `/api/tracks/{id}` | full metadata (artist, album, duration, artwork) |
| GET | `/api/tracks/{id}/stream?quality=low\|medium\|high&container=mp4\|webm` | resolves the audio; 200 only if it is playable now |
| GET | `/api/tracks/{id}/audio?...` | the audio bytes (range requests supported) for `<audio>` |
| GET | `/api/artists/{id}` | header, top tracks, album/single/video/related shelves |
| GET | `/api/albums/{id}` | album with its tracks in order |
| GET | `/api/playlists/{id}` (`?cursor=` for more) | tracks in playlist order |
| GET | `/api/lyrics/{trackId}` | synced when available (`startMs` per line), 404 when none |
| GET | `/api/library/favorites` · PUT/DELETE/GET `/api/library/favorites/{trackId}` | |
| GET/POST/DELETE | `/api/library/history` (POST body `{"trackId"}`) · GET `/api/library/recent` | |
| GET/POST | `/api/library/playlists` · GET/PATCH/DELETE `/api/library/playlists/{id}` | |
| POST | `/api/library/playlists/{id}/tracks` · DELETE `/api/library/playlists/{id}/entries/{entryId}` | |

## Layout

```
src/
  main.rs, lib.rs, config.rs, errors.rs
  models/        API data types
  providers/     traits.rs (MusicProvider, StreamProvider, LyricsProvider)
                 youtube_music/ (InnerTube client, page parsers, player/stream parsing)
                 lrclib.rs
  services/      catalog (cache + request coalescing), streaming (resolve + relay), lyrics
  database/      SQLite library (sqlx, migrations/)
  routes/        Axum handlers, validation, JSON errors, CORS, rate limit
tests/streaming.rs  relay tests against a local fake media host
```

Routes and services only see the provider traits. To change the music
source, implement them for a new provider and wire it in `lib.rs`.

## How it maps to Noize

| Noize piece | What it does there | Here |
|---|---|---|
| `dart_ytmusic_api` (`yt_music.dart`, `parsers/`) | YouTube Music search/browse via InnerTube `WEB_REMIX` | `providers/youtube_music/{client,parse}.rs` |
| `dart_ytmusic_api.getTimedLyrics` (Android client browse of the `MPLY…` lyrics tab) | synced lyrics | `YouTubeMusic::lyrics`, `parse::lyrics` |
| `lrclib_services.dart` | LRCLIB lyrics | `providers/lrclib.rs` (fallback) |
| `youtube_explode_dart` `StreamClient.getManifest` with the `ANDROID_VR` client | audio formats with direct URLs | `providers/youtube_music/player.rs` |
| `yt-stream.dart` quality picks (itags 140/251/249/139) | low / medium / high | `services::streaming::choose` |
| `audio_url_service.dart` cache keyed by `expire` | expiring URL cache | moka cache that expires each entry before its URL does; renews on 403/410 |
| `jiosaavn_isolate.dart` | alternative source | not implemented |

## Reliability

12 s upstream timeout, 3 attempts with backoff for timeouts and 5xx only, at most
8 concurrent upstream calls, 30 min metadata cache with request coalescing,
per-IP rate limit (20/s, burst 60), structured logs (`KOE_LOG_FORMAT=json`).
Audio is streamed through without being buffered in memory.

## Limits, stated plainly

* **Playback depends on YouTube accepting the server's address.** From cloud or
  datacenter IPs YouTube often answers `LOGIN_REQUIRED: Sign in to confirm you're not a bot`;
  the API returns that as `502 source_refused`. It does not try to get around it,
  and it does not work around DRM or signature-ciphered streams. From a home connection
  this is normally not an issue.
* Anonymous playlist paging returns at most around 100 tracks for some editorial
  (`RDCLAK…`) playlists, because the source keeps answering with the first page.
* Search results in the "All" tab omit album and duration for some rows. `GET /api/tracks/{id}` has them.
* Not implemented: downloads, JioSaavn, preferences storage, signed-in features.

## Licences

Studied for behaviour, not copied: Noize (GPL-3.0), dart_ytmusic_api (GPL-3.0),
youtube_explode_dart (BSD-3-Clause), jiosaavn (MIT). The request shapes
(client names and versions, endpoint names, filter tokens) are facts about the
upstream API. No source code from those projects is included.
