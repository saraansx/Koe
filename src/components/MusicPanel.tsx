import { useCallback, useEffect, useRef, useState, type FormEvent } from "react";
import {
  api,
  ApiError,
  artistNames,
  artwork,
  clock,
  type Item,
  type SearchType,
  type Track,
} from "../lib/api";
import type { Player } from "../lib/player";
import { Search } from "./icons";

export type PanelView = "home" | "liked";

interface MusicPanelProps {
  view: PanelView;
  player: Player;
  libraryVersion: number;
}

const TABS: ReadonlyArray<{ id: SearchType; label: string }> = [
  { id: "all", label: "All" },
  { id: "songs", label: "Songs" },
  { id: "albums", label: "Albums" },
  { id: "artists", label: "Artists" },
  { id: "playlists", label: "Playlists" },
];

function message(error: unknown): string {
  return error instanceof ApiError ? error.message : "Something went wrong.";
}

export function MusicPanel({ view, player, libraryVersion }: MusicPanelProps) {
  const [query, setQuery] = useState("");
  const [submitted, setSubmitted] = useState("");
  const [tab, setTab] = useState<SearchType>("all");
  const [results, setResults] = useState<Item[]>([]);
  const [cursor, setCursor] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [recent, setRecent] = useState<Track[]>([]);
  const [liked, setLiked] = useState<Track[]>([]);
  const ticket = useRef(0);

  useEffect(() => {
    let alive = true;
    api.recent(12).then((r) => alive && setRecent(r.items.map((p) => p.track)), () => undefined);
    api.favorites().then((r) => alive && setLiked(r.items.map((f) => f.track)), () => undefined);
    return () => {
      alive = false;
    };
  }, [libraryVersion]);

  const run = useCallback(async (q: string, type: SearchType, more?: string) => {
    const mine = ++ticket.current;
    setLoading(true);
    setError(null);
    try {
      const page = await api.search(q, type, more);
      if (mine !== ticket.current) return;
      setResults((old) => (more ? [...old, ...page.items] : page.items));
      setCursor(page.nextCursor);
    } catch (e) {
      if (mine === ticket.current) setError(message(e));
    } finally {
      if (mine === ticket.current) setLoading(false);
    }
  }, []);

  const submit = (event: FormEvent) => {
    event.preventDefault();
    const q = query.trim();
    if (!q) return;
    setSubmitted(q);
    void run(q, tab);
  };

  const switchTab = (next: SearchType) => {
    setTab(next);
    if (submitted) void run(submitted, next);
  };

  const tracks = results.flatMap((item) => (item.type === "track" ? [item as Track] : []));
  const others = results.filter((item) => item.type !== "track");

  if (view === "liked") {
    return (
      <section className="mt-8">
        <h2 className="font-display text-[15px] font-semibold text-white/85">Liked Songs</h2>
        {liked.length === 0 ? (
          <p className="mt-2 text-[12.5px] text-white/40">Songs you like show up here.</p>
        ) : (
          <TrackList tracks={liked} player={player} />
        )}
      </section>
    );
  }

  return (
    <>
      <form onSubmit={submit} className="mt-7 flex max-w-[560px] items-center gap-2.5 rounded-full border border-white/[0.08] bg-white/[0.04] px-4 py-2.5 focus-within:border-white/20">
        <Search size={15} strokeWidth={1.8} className="flex-none text-white/40" />
        <input
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search songs, albums, artists, playlists"
          aria-label="Search"
          maxLength={200}
          className="min-w-0 flex-1 bg-transparent text-[13px] text-white placeholder:text-white/30 outline-none select-text"
        />
      </form>

      {submitted ? (
        <section className="mt-6">
          <div className="flex gap-1.5">
            {TABS.map((t) => (
              <button
                key={t.id}
                type="button"
                onClick={() => switchTab(t.id)}
                className={`rounded-full px-3 py-1 text-[12px] transition-colors duration-150 ${
                  tab === t.id ? "bg-white text-black" : "bg-white/[0.06] text-white/60 hover:text-white"
                }`}
              >
                {t.label}
              </button>
            ))}
          </div>
          {error ? <p className="mt-4 text-[12.5px] text-red-300/80">{error}</p> : null}
          {!loading && !error && results.length === 0 ? (
            <p className="mt-4 text-[12.5px] text-white/40">No results for “{submitted}”.</p>
          ) : null}
          {tracks.length > 0 ? <TrackList tracks={tracks} player={player} /> : null}
          {others.length > 0 ? (
            <div className="mt-5 grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-4">
              {others.map((item) => (
                <Tile key={`${item.type}-${item.id}`} item={item} />
              ))}
            </div>
          ) : null}
          {loading ? <p className="mt-4 text-[12px] text-white/35">Searching…</p> : null}
          {cursor && !loading ? (
            <button
              type="button"
              onClick={() => void run(submitted, tab, cursor)}
              className="mt-4 rounded-full bg-white/[0.06] px-4 py-1.5 text-[12px] text-white/70 hover:text-white"
            >
              Load more
            </button>
          ) : null}
        </section>
      ) : (
        <section className="mt-8">
          <h2 className="font-display text-[15px] font-semibold text-white/85">Recently played</h2>
          {recent.length === 0 ? (
            <p className="mt-2 text-[12.5px] text-white/40">
              Search above and play something. It will show up here.
            </p>
          ) : (
            <TrackList tracks={recent} player={player} />
          )}
        </section>
      )}
    </>
  );
}

function TrackList({ tracks, player }: { tracks: Track[]; player: Player }) {
  return (
    <ol className="mt-3 flex flex-col">
      {tracks.map((track, index) => {
        const active = player.current?.id === track.id;
        return (
          <li key={`${track.id}-${index}`}>
            <button
              type="button"
              onClick={() => player.playList(tracks, index)}
              className={`flex w-full items-center gap-3 rounded-xl px-2 py-1.5 text-left transition-colors duration-150 hover:bg-white/[0.05] ${
                active ? "bg-white/[0.06]" : ""
              }`}
            >
              <img
                src={artwork(track.thumbnails, 60)}
                alt=""
                loading="lazy"
                draggable={false}
                className="size-10 flex-none rounded-[8px] bg-white/[0.04] object-cover"
              />
              <span className="min-w-0 flex-1">
                <span className={`block truncate text-[13px] font-medium ${active ? "text-[#a78bfa]" : "text-white/90"}`}>
                  {track.title}
                </span>
                <span className="block truncate text-[11.5px] text-white/40">
                  {artistNames(track)}
                  {track.album ? ` · ${track.album.title}` : ""}
                </span>
              </span>
              <span className="flex-none text-[11px] tabular-nums text-white/35">
                {track.durationSeconds ? clock(track.durationSeconds) : ""}
              </span>
            </button>
          </li>
        );
      })}
    </ol>
  );
}

function Tile({ item }: { item: Exclude<Item, { type: "track" }> }) {
  const title = item.type === "artist" ? item.name : item.title;
  const subtitle =
    item.type === "album"
      ? [item.kind, artistNames(item), item.year].filter(Boolean).join(" · ")
      : item.subtitle;
  return (
    <div className="min-w-0" title={title}>
      <img
        src={artwork(item.thumbnails, 200)}
        alt=""
        loading="lazy"
        draggable={false}
        className={`aspect-square w-full bg-white/[0.04] object-cover ${item.type === "artist" ? "rounded-full" : "rounded-[12px]"}`}
      />
      <div className="mt-2 truncate text-[12.5px] font-medium text-white/85">{title}</div>
      <div className="truncate text-[11px] text-white/40">{subtitle}</div>
    </div>
  );
}
