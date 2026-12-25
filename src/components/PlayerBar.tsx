import { artistNames, artwork, clock } from "../lib/api";
import type { Player } from "../lib/player";
import { BrandMark } from "./BrandMark";
import { Heart, ListMusic, Pause, Play, Repeat, Shuffle, SkipBack, SkipForward } from "./icons";

interface PlayerBarProps {
  queueOpen: boolean;
  onToggleQueue: () => void;
  player: Player;
}

const GHOST =
  "grid place-items-center rounded-full text-white/40 transition-colors duration-150 hover:text-white disabled:pointer-events-none disabled:opacity-35";

export function PlayerBar({ queueOpen, onToggleQueue, player }: PlayerBarProps) {
  const track = player.current;
  const art = track ? artwork(track.thumbnails, 100) : undefined;
  const busy = player.status === "loading";
  const progress = player.duration > 0 ? Math.min(1, player.position / player.duration) : 0;
  return (
    <footer className="relative z-40 flex h-[84px] flex-none items-center gap-4 border-t border-white/[0.07] bg-[#08090b] px-4">
      <div className="flex w-[248px] min-w-0 flex-none items-center gap-3">
        <span className="grid size-[52px] flex-none place-items-center overflow-hidden rounded-[8px] bg-white/[0.03]">
          {art ? (
            <img src={art} alt="" className="size-full object-cover" draggable={false} />
          ) : (
            <BrandMark className="size-8 rounded-[8px] opacity-30 grayscale" />
          )}
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate font-display text-[13px] font-semibold text-white/85">
            {track ? track.title : "Nothing playing"}
          </span>
          <span
            className={`block truncate text-[11.5px] ${player.error ? "text-red-300/80" : "text-white/35"}`}
            title={player.error ?? undefined}
          >
            {player.error ?? (track ? artistNames(track) : "Pick something from your library")}
          </span>
        </span>
        {track ? (
          <button
            type="button"
            onClick={player.toggleFavorite}
            aria-label={player.favorite ? "Remove from Liked Songs" : "Add to Liked Songs"}
            aria-pressed={player.favorite}
            className={`grid size-8 flex-none place-items-center rounded-full transition-colors duration-150 ${
              player.favorite ? "text-[#a78bfa]" : "text-white/40 hover:text-white"
            }`}
          >
            <Heart size={15} strokeWidth={player.favorite ? 0 : 1.8} fill={player.favorite ? "currentColor" : "none"} />
          </button>
        ) : null}
      </div>

      <div className="flex min-w-0 flex-1 flex-col items-center gap-2">
        <div className="flex items-center gap-1.5">
          <button type="button" disabled aria-label="Shuffle" className={`${GHOST} size-8`}>
            <Shuffle size={14} strokeWidth={1.7} />
          </button>
          <button
            type="button"
            disabled={!track}
            onClick={player.previous}
            aria-label="Previous"
            className={`${GHOST} size-8`}
          >
            <SkipBack size={15} strokeWidth={1.8} />
          </button>
          <button
            type="button"
            disabled={!track}
            onClick={player.toggle}
            aria-label={player.status === "playing" ? "Pause" : "Play"}
            className={`grid size-9 place-items-center rounded-full transition-colors duration-150 disabled:opacity-40 ${
              track ? "bg-white text-black hover:bg-white/90" : "bg-white/[0.08] text-white/50"
            } ${busy ? "animate-pulse" : ""}`}
          >
            {player.status === "playing" ? (
              <Pause size={15} strokeWidth={0} fill="currentColor" />
            ) : (
              <Play size={15} strokeWidth={0} fill="currentColor" />
            )}
          </button>
          <button
            type="button"
            disabled={!track || player.index >= player.queue.length - 1}
            onClick={player.next}
            aria-label="Next"
            className={`${GHOST} size-8`}
          >
            <SkipForward size={15} strokeWidth={1.8} />
          </button>
          <button type="button" disabled aria-label="Repeat" className={`${GHOST} size-8`}>
            <Repeat size={14} strokeWidth={1.7} />
          </button>
        </div>

        <div className="flex w-full max-w-[520px] items-center gap-2.5">
          <span className="w-8 text-right text-[10.5px] tabular-nums text-white/35">
            {clock(player.position)}
          </span>
          <div
            role="slider"
            tabIndex={track ? 0 : -1}
            aria-label="Seek"
            aria-valuemin={0}
            aria-valuemax={Math.round(player.duration)}
            aria-valuenow={Math.round(player.position)}
            onClick={(event) => {
              if (!player.duration) return;
              const box = event.currentTarget.getBoundingClientRect();
              player.seek(((event.clientX - box.left) / box.width) * player.duration);
            }}
            onKeyDown={(event) => {
              if (event.key === "ArrowRight") player.seek(player.position + 5);
              else if (event.key === "ArrowLeft") player.seek(Math.max(0, player.position - 5));
            }}
            className="h-[4px] flex-1 cursor-pointer overflow-hidden rounded-full bg-white/[0.08]"
          >
            <div className="h-full rounded-full bg-white/85" style={{ width: `${progress * 100}%` }} />
          </div>
          <span className="w-8 text-[10.5px] tabular-nums text-white/35">{clock(player.duration)}</span>
        </div>
      </div>

      <div className="flex w-[248px] flex-none items-center justify-end gap-1">
        <button
          type="button"
          onClick={onToggleQueue}
          aria-label="Queue"
          title="Queue"
          aria-pressed={queueOpen}
          className={`grid size-8 place-items-center rounded-full transition-colors duration-150 ${
            queueOpen ? "bg-white/10 text-white" : "text-white/40 hover:text-white"
          }`}
        >
          <ListMusic size={14} strokeWidth={1.7} />
        </button>
      </div>
    </footer>
  );
}
