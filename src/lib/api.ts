// Client for the Koe Rust backend (rust-backend/). The base URL comes from
// VITE_KOE_API_URL and defaults to the backend's default bind address.

export const API_URL = (import.meta.env.VITE_KOE_API_URL ?? "http://127.0.0.1:8787").replace(/\/$/, "");

export interface Thumbnail {
  url: string;
  width: number;
  height: number;
}

export interface ArtistRef {
  id: string | null;
  name: string;
}

export interface Track {
  id: string;
  title: string;
  artists: ArtistRef[];
  album: { id: string | null; title: string } | null;
  durationSeconds: number | null;
  thumbnails: Thumbnail[];
  explicit: boolean;
}

export interface ArtistSummary {
  id: string;
  name: string;
  subtitle: string | null;
  thumbnails: Thumbnail[];
}

export interface AlbumSummary {
  id: string;
  title: string;
  kind: string | null;
  artists: ArtistRef[];
  year: string | null;
  thumbnails: Thumbnail[];
}

export interface PlaylistSummary {
  id: string;
  title: string;
  subtitle: string | null;
  thumbnails: Thumbnail[];
}

export type Item =
  | ({ type: "track" } & Track)
  | ({ type: "artist" } & ArtistSummary)
  | ({ type: "album" } & AlbumSummary)
  | ({ type: "playlist" } & PlaylistSummary);

export interface Page<T> {
  items: T[];
  nextCursor: string | null;
}

export interface StreamInfo {
  trackId: string;
  url: string;
  mimeType: string;
  bitrate: number;
  durationMs: number | null;
  expiresAt: number;
}

export interface Play {
  playedAt: number;
  track: Track;
}

export interface Favorite {
  addedAt: number;
  track: Track;
}

export type SearchType = "all" | "songs" | "artists" | "albums" | "playlists";

export class ApiError extends Error {
  constructor(
    readonly status: number,
    readonly code: string,
    message: string,
  ) {
    super(message);
  }
}

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  let response: Response;
  try {
    response = await fetch(`${API_URL}${path}`, {
      ...init,
      headers: init?.body ? { "content-type": "application/json" } : undefined,
    });
  } catch {
    throw new ApiError(0, "offline", "The Koe backend is not running.");
  }
  if (response.status === 204 || response.status === 201 && response.headers.get("content-length") === "0") {
    return undefined as T;
  }
  const body = await response.json().catch(() => null);
  if (!response.ok) {
    const error = body?.error ?? {};
    throw new ApiError(response.status, error.code ?? "unknown", error.message ?? response.statusText);
  }
  return body as T;
}

const id = encodeURIComponent;

export const api = {
  search: (q: string, type: SearchType = "all", cursor?: string) => {
    const params = new URLSearchParams({ q, type });
    if (cursor) params.set("cursor", cursor);
    return request<Page<Item>>(`/api/search?${params}`);
  },
  track: (trackId: string) => request<Track>(`/api/tracks/${id(trackId)}`),
  /** Resolves only when the track can actually be played right now. */
  stream: (trackId: string) => request<StreamInfo>(`/api/tracks/${id(trackId)}/stream`),
  audioUrl: (info: StreamInfo) => `${API_URL}${info.url}`,
  favorites: () => request<{ items: Favorite[] }>("/api/library/favorites"),
  isFavorite: (trackId: string) =>
    request<{ favorite: boolean }>(`/api/library/favorites/${id(trackId)}`),
  setFavorite: (trackId: string, favorite: boolean) =>
    request<unknown>(`/api/library/favorites/${id(trackId)}`, { method: favorite ? "PUT" : "DELETE" }),
  recordPlay: (trackId: string) =>
    request<unknown>("/api/library/history", { method: "POST", body: JSON.stringify({ trackId }) }),
  recent: (limit = 20) => request<{ items: Play[] }>(`/api/library/recent?limit=${limit}`),
};

export function artwork(thumbnails: Thumbnail[], min = 120): string | undefined {
  const sorted = [...thumbnails].sort((a, b) => a.width - b.width);
  return (sorted.find((t) => t.width >= min) ?? sorted[sorted.length - 1])?.url;
}

export function artistNames(track: Pick<Track, "artists">): string {
  return track.artists.map((a) => a.name).join(", ");
}

export function clock(seconds: number | null | undefined): string {
  if (!seconds || !Number.isFinite(seconds)) return "0:00";
  const s = Math.floor(seconds);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}
