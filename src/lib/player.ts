import { useCallback, useEffect, useRef, useState } from "react";
import { api, ApiError, type Track } from "./api";

export type PlayerStatus = "idle" | "loading" | "playing" | "paused" | "error";

export interface Player {
  queue: Track[];
  index: number;
  current: Track | null;
  status: PlayerStatus;
  error: string | null;
  position: number;
  duration: number;
  favorite: boolean;
  playList: (tracks: Track[], start: number) => void;
  toggle: () => void;
  next: () => void;
  previous: () => void;
  seek: (seconds: number) => void;
  toggleFavorite: () => void;
}

/** One <audio> element fed by the backend's audio relay. */
export function usePlayer(onLibraryChange: () => void): Player {
  const audio = useRef<HTMLAudioElement | null>(null);
  const [queue, setQueue] = useState<Track[]>([]);
  const [index, setIndex] = useState(-1);
  const [status, setStatus] = useState<PlayerStatus>("idle");
  const [error, setError] = useState<string | null>(null);
  const [position, setPosition] = useState(0);
  const [duration, setDuration] = useState(0);
  const [favorite, setFavorite] = useState(false);
  const request = useRef(0);
  const current = index >= 0 ? (queue[index] ?? null) : null;
  const libraryChanged = useRef(onLibraryChange);
  libraryChanged.current = onLibraryChange;

  if (audio.current === null && typeof Audio !== "undefined") {
    audio.current = new Audio();
    audio.current.preload = "auto";
  }

  useEffect(() => {
    const el = audio.current;
    if (!el) return undefined;
    const time = () => setPosition(el.currentTime);
    const meta = () => setDuration(Number.isFinite(el.duration) ? el.duration : 0);
    const playing = () => setStatus("playing");
    const paused = () => setStatus((s) => (s === "loading" || s === "error" ? s : "paused"));
    const ended = () => setIndex((i) => i + 1);
    const failed = () => {
      setStatus("error");
      setError("Playback failed. The stream may have expired. Press play to retry.");
    };
    el.addEventListener("timeupdate", time);
    el.addEventListener("loadedmetadata", meta);
    el.addEventListener("playing", playing);
    el.addEventListener("pause", paused);
    el.addEventListener("ended", ended);
    el.addEventListener("error", failed);
    return () => {
      el.removeEventListener("timeupdate", time);
      el.removeEventListener("loadedmetadata", meta);
      el.removeEventListener("playing", playing);
      el.removeEventListener("pause", paused);
      el.removeEventListener("ended", ended);
      el.removeEventListener("error", failed);
      el.pause();
    };
  }, []);

  const load = useCallback(async (track: Track) => {
    const el = audio.current;
    if (!el) return;
    const ticket = ++request.current;
    el.pause();
    setStatus("loading");
    setError(null);
    setPosition(0);
    setDuration(track.durationSeconds ?? 0);
    try {
      const info = await api.stream(track.id);
      if (ticket !== request.current) return;
      el.src = api.audioUrl(info);
      await el.play();
      api.recordPlay(track.id).then(() => libraryChanged.current(), () => undefined);
    } catch (e) {
      if (ticket !== request.current) return;
      if (e instanceof DOMException && e.name === "AbortError") return;
      setStatus("error");
      setError(e instanceof ApiError ? e.message : "This track could not be played.");
    }
  }, []);

  useEffect(() => {
    if (!current) {
      if (index >= queue.length && queue.length > 0) setStatus("paused");
      return;
    }
    void load(current);
    let alive = true;
    api.isFavorite(current.id).then(
      (r) => alive && setFavorite(r.favorite),
      () => alive && setFavorite(false),
    );
    return () => {
      alive = false;
    };
    // Reload only when the queue position or the track itself changes.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [index, current?.id, load]);

  const playList = useCallback((tracks: Track[], start: number) => {
    setQueue(tracks);
    setIndex(start);
  }, []);

  const toggle = useCallback(() => {
    const el = audio.current;
    if (!el || !current) return;
    if (status === "error") void load(current);
    else if (el.paused) void el.play().catch(() => undefined);
    else el.pause();
  }, [current, status, load]);

  const next = useCallback(() => setIndex((i) => Math.min(i + 1, queue.length - 1)), [queue.length]);
  const previous = useCallback(() => {
    const el = audio.current;
    if (el && el.currentTime > 3) el.currentTime = 0;
    else setIndex((i) => Math.max(i - 1, 0));
  }, []);
  const seek = useCallback((seconds: number) => {
    if (audio.current) audio.current.currentTime = seconds;
  }, []);
  const toggleFavorite = useCallback(() => {
    if (!current) return;
    const wanted = !favorite;
    setFavorite(wanted);
    api.setFavorite(current.id, wanted).then(
      () => libraryChanged.current(),
      () => setFavorite(!wanted),
    );
  }, [current, favorite]);

  return {
    queue, index, current, status, error, position, duration, favorite,
    playList, toggle, next, previous, seek, toggleFavorite,
  };
}
