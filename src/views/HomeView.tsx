import { useCallback, useEffect, useRef, useState } from "react";
import { BrandMark } from "../components/BrandMark";
import { CaptionButtons } from "../components/CaptionButtons";
import { MusicPanel, type PanelView } from "../components/MusicPanel";
import { PlayerBar } from "../components/PlayerBar";
import { api, artistNames, artwork } from "../lib/api";
import { usePlayer } from "../lib/player";
import {
  Download,
  Heart,
  Library as LibraryIcon,
  ListMusic,
  LogOut,
  Pin,
  Plus,
  X,
} from "../components/icons";

interface HomeViewProps {
  name: string;
  onSignOut: () => void;
}

const GHOST =
  "grid place-items-center rounded-full text-white/40 transition-colors duration-150 hover:text-white";
const RAIL_WIDTH = 80;
const SIDEBAR_MIN = 240;
const SIDEBAR_MAX = 480;
const SIDEBAR_DEFAULT = 328;
const FOLD_AT = 160;
const SNAP_MS = 280;
const FOLDERS = [
  {
    label: "Liked Songs",
    art: "bg-[linear-gradient(135deg,#c4b5fd_0%,#7c5cff_52%,#5b3df5_100%)] shadow-[inset_0_1px_0_rgba(255,255,255,0.3),0_6px_16px_rgba(80,60,240,0.25)]",
  },
  {
    label: "Downloads",
    art: "bg-[linear-gradient(135deg,#93c5fd_0%,#3b82f6_52%,#2563eb_100%)] shadow-[inset_0_1px_0_rgba(255,255,255,0.3),0_6px_16px_rgba(37,99,235,0.25)]",
  },
] as const;

function foldsLibrary(requested: number, folded: boolean, byKey: boolean, current: number): boolean {
  if (!byKey) return requested < FOLD_AT;
  if (folded) return requested <= RAIL_WIDTH;
  return requested <= RAIL_WIDTH || (requested < SIDEBAR_MIN && current <= SIDEBAR_MIN);
}

function greeting(): string {
  const hour = new Date().getHours();
  if (hour < 5) return "Still up";
  if (hour < 12) return "Good morning";
  if (hour < 18) return "Good afternoon";
  return "Good evening";
}

export function HomeView({ name, onSignOut }: HomeViewProps) {
  const [queueOpen, setQueueOpen] = useState(false);
  const [view, setView] = useState<PanelView>("home");
  const [libraryVersion, setLibraryVersion] = useState(0);
  const bumpLibrary = useCallback(() => setLibraryVersion((v) => v + 1), []);
  const player = usePlayer(bumpLibrary);
  const [likedCount, setLikedCount] = useState(0);
  const [dragging, setDragging] = useState(false);
  const [snap, setSnap] = useState(false);
  const [preferred, setPreferred] = useState(() => {
    const saved = Number(window.localStorage.getItem("koe.sidebarWidth"));
    return Number.isFinite(saved) && saved >= SIDEBAR_MIN && saved <= SIDEBAR_MAX
      ? saved
      : SIDEBAR_DEFAULT;
  });
  const [folded, setFolded] = useState(() => {
    const savedFolded = window.localStorage.getItem("koe.sidebarFolded");
    if (savedFolded !== null) return savedFolded === "1";
    const saved = Number(window.localStorage.getItem("koe.sidebarWidth"));
    return Number.isFinite(saved) && saved > 0 && saved < FOLD_AT;
  });
  const dragStart = useRef<{
    id: number;
    x: number;
    width: number;
    target: HTMLDivElement;
  } | null>(null);
  const snapTimer = useRef<number | undefined>(undefined);
  const applyResizeRef = useRef<(requested: number, byKey: boolean) => void>(() => undefined);
  const sidebarWidth = folded ? RAIL_WIDTH : preferred;
  const rail = folded;
  const initial = name.trim().charAt(0).toUpperCase() || "K";

  useEffect(() => {
    window.localStorage.setItem("koe.sidebarWidth", String(preferred));
  }, [preferred]);

  useEffect(() => {
    window.localStorage.setItem("koe.sidebarFolded", folded ? "1" : "0");
  }, [folded]);

  useEffect(() => () => window.clearTimeout(snapTimer.current), []);

  useEffect(() => {
    let alive = true;
    api.favorites().then((r) => alive && setLikedCount(r.items.length), () => undefined);
    return () => {
      alive = false;
    };
  }, [libraryVersion]);

  const openFolder = (index: number): void => {
    if (index === 0) setView((v) => (v === "liked" ? "home" : "liked"));
  };

  const snapOnce = useCallback((): void => {
    setSnap(true);
    window.clearTimeout(snapTimer.current);
    snapTimer.current = window.setTimeout(() => setSnap(false), SNAP_MS);
  }, []);

  const applyResize = (requested: number, byKey: boolean): void => {
    const nextFolded = foldsLibrary(requested, folded, byKey, sidebarWidth);
    if (nextFolded !== folded) {
      setFolded(nextFolded);
      snapOnce();
    }
    if (requested < FOLD_AT) return;
    if (byKey && nextFolded) return;
    const clamped = Math.min(SIDEBAR_MAX, Math.max(SIDEBAR_MIN, Math.round(requested)));
    setPreferred((current) => (current === clamped ? current : clamped));
  };
  applyResizeRef.current = applyResize;

  const toggleFolded = (): void => {
    setFolded((value) => !value);
    snapOnce();
  };

  const endDrag = useCallback((): void => {
    const current = dragStart.current;
    if (!current) return;
    dragStart.current = null;
    setDragging(false);
    try {
      if (current.target.hasPointerCapture(current.id)) {
        current.target.releasePointerCapture(current.id);
      }
    } catch {
      undefined;
    }
  }, []);

  useEffect(() => {
    if (!dragging) return undefined;
    const root = document.documentElement;
    root.classList.add("panel-resizing");
    const cancel = (event: KeyboardEvent): void => {
      if (event.key !== "Escape" || !dragStart.current) return;
      event.preventDefault();
      event.stopPropagation();
      const start = dragStart.current.width;
      endDrag();
      applyResizeRef.current(start, false);
    };
    window.addEventListener("keydown", cancel, true);
    window.addEventListener("blur", endDrag);
    return () => {
      root.classList.remove("panel-resizing");
      window.removeEventListener("keydown", cancel, true);
      window.removeEventListener("blur", endDrag);
    };
  }, [dragging, endDrag]);

  const resetWidth = (): void => {
    setFolded(false);
    setPreferred(SIDEBAR_DEFAULT);
    snapOnce();
  };

  const openLibrary = (): void => {
    if (!folded) return;
    setFolded(false);
    snapOnce();
  };

  return (
    <div
      className="relative flex h-dvh animate-koe-home select-none flex-col overflow-hidden bg-base text-white motion-reduce:animate-none"
      data-koe-root
    >
      <div className="relative flex min-h-0 flex-1 gap-2.5 px-2.5 pt-9 pb-2.5">
        <div
          className={`relative flex flex-none ${snap ? "koe-side-snap" : ""}`}
          style={{ width: sidebarWidth }}
        >
          <aside
            id="koe-library-panel"
            className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-2xl border border-white/[0.06] bg-[#0b0c0e]/70 backdrop-blur-2xl"
          >
            {rail ? (
              <>
                <div className="flex flex-none flex-col items-center gap-1 pt-3 pb-1">
                  <button
                    type="button"
                    onClick={openLibrary}
                    aria-label="Open Your Library"
                    title="Open Your Library"
                    className="grid size-10 flex-none place-items-center rounded-full text-white/70 transition-colors duration-150 hover:bg-white/[0.06] hover:text-white"
                  >
                    <LibraryIcon size={20} strokeWidth={1.7} />
                  </button>
                  <button
                    type="button"
                    aria-label="Create playlist"
                    title="Create playlist"
                    className="grid size-10 flex-none place-items-center rounded-full text-white/45 transition-colors duration-150 hover:bg-white/[0.06] hover:text-white"
                  >
                    <Plus size={20} strokeWidth={1.8} />
                  </button>
                </div>

                <div className="mt-0.5 flex min-h-0 flex-1 scroll-smooth flex-col items-center gap-2 overflow-y-auto overscroll-contain px-1.5 pb-2 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
                  {FOLDERS.map((folder, index) => (
                    <button
                      key={folder.label}
                      type="button"
                      aria-label={folder.label}
                      title={folder.label}
                      onClick={() => openFolder(index)}
                      className={`grid size-12 flex-none place-items-center rounded-[10px] text-white transition-transform duration-150 hover:scale-105 ${folder.art}`}
                    >
                      {index === 0 ? (
                        <Heart size={20} strokeWidth={0} fill="currentColor" />
                      ) : (
                        <Download size={20} strokeWidth={2} />
                      )}
                    </button>
                  ))}
                </div>

                <div className="flex flex-none flex-col items-center gap-1.5 border-t border-white/[0.06] py-2.5">
                  <span className="grid size-8 flex-none place-items-center rounded-full bg-white/[0.09] text-[12px] font-semibold text-white/85">
                    {initial}
                  </span>
                  <button
                    type="button"
                    onClick={onSignOut}
                    aria-label="Sign out"
                    title="Sign out"
                    className="grid size-8 flex-none place-items-center rounded-full text-white/35 transition-colors duration-150 hover:bg-white/[0.06] hover:text-white"
                  >
                    <LogOut size={14} strokeWidth={1.6} />
                  </button>
                </div>
              </>
            ) : (
              <>
                <div className="flex h-14 flex-none items-center gap-2.5 px-4" data-tauri-drag-region>
                  <BrandMark className="size-[24px] flex-none rounded-[6px]" data-tauri-drag-region />
                  <span
                    className="flex-1 font-display text-[16.5px] leading-none font-semibold tracking-[-0.015em] text-white/90"
                    data-tauri-drag-region
                  >
                    Koe
                  </span>
                  <button
                    type="button"
                    aria-label="Create playlist"
                    title="Create playlist"
                    className="grid size-8 flex-none place-items-center rounded-full text-white/45 transition-colors duration-150 hover:bg-white/[0.07] hover:text-white"
                  >
                    <Plus size={17} strokeWidth={1.8} />
                  </button>
                </div>

                <div className="flex flex-none items-center gap-1.5 px-4 pb-2" data-tauri-drag-region>
                  <LibraryIcon size={13} strokeWidth={1.8} className="text-white/35" />
                  <span className="text-[12px] font-medium text-white/45">Your library</span>
                </div>

                <nav className="flex flex-none flex-col gap-0.5 px-2">
                  {FOLDERS.map((folder, index) => (
                    <button
                      key={folder.label}
                      type="button"
                      onClick={() => openFolder(index)}
                      aria-pressed={index === 0 ? view === "liked" : undefined}
                      className="flex w-full items-center gap-3 rounded-xl px-2 py-1.5 text-left transition-colors duration-150 hover:bg-white/[0.05]"
                    >
                      <span
                        className={`grid size-10 flex-none place-items-center rounded-[11px] text-white ${folder.art}`}
                      >
                        {index === 0 ? (
                          <Heart size={16} strokeWidth={0} fill="currentColor" />
                        ) : (
                          <Download size={16} strokeWidth={2} />
                        )}
                      </span>
                      <span className="min-w-0 flex-1">
                        <span className="block truncate text-[13px] font-semibold text-white/90">
                          {folder.label}
                        </span>
                        <span className="block truncate text-[11px] text-white/35">
                          {index === 0 ? `Playlist · ${likedCount} tracks` : "Not available yet"}
                        </span>
                      </span>
                      <span className="grid size-7 flex-none place-items-center rounded-full text-white/35 transition-colors duration-150 hover:text-white/80">
                        <Pin size={15} strokeWidth={1.6} className="rotate-45" />
                      </span>
                    </button>
                  ))}
                </nav>

                <div className="min-h-0 flex-1" />

                <div className="flex-none border-t border-white/[0.06] p-2">
                  <div className="flex items-center gap-2.5 rounded-[10px] px-2 py-1.5">
                    <span className="grid size-8 flex-none place-items-center rounded-full bg-white/[0.09] text-[12px] font-semibold text-white/85">
                      {initial}
                    </span>
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-[13px] font-medium text-white/90">
                        {name}
                      </span>
                      <span className="block truncate text-[11px] text-white/35">Local profile</span>
                    </span>
                    <button
                      type="button"
                      onClick={onSignOut}
                      aria-label="Sign out"
                      title="Sign out"
                      className="grid size-8 flex-none place-items-center rounded-full text-white/35 transition-colors duration-150 hover:bg-white/[0.06] hover:text-white"
                    >
                      <LogOut size={14} strokeWidth={1.6} />
                    </button>
                  </div>
                </div>
              </>
            )}
          </aside>

          <div
            role="separator"
            aria-orientation="vertical"
            aria-label="Resize sidebar"
            aria-controls="koe-library-panel"
            aria-valuemin={RAIL_WIDTH}
            aria-valuemax={SIDEBAR_MAX}
            aria-valuenow={sidebarWidth}
            aria-valuetext={`${sidebarWidth} pixels`}
            tabIndex={0}
            title="Drag to resize. Double-click to reset."
            onPointerDown={(event) => {
              if (event.button !== 0) return;
              event.preventDefault();
              event.currentTarget.focus({ preventScroll: true });
              try {
                event.currentTarget.setPointerCapture(event.pointerId);
              } catch {
                undefined;
              }
              dragStart.current = {
                id: event.pointerId,
                x: event.clientX,
                width: sidebarWidth,
                target: event.currentTarget,
              };
              setDragging(true);
            }}
            onPointerMove={(event) => {
              const start = dragStart.current;
              if (!start || start.id !== event.pointerId) return;
              applyResize(start.width + event.clientX - start.x, false);
            }}
            onPointerUp={(event) => {
              if (!dragStart.current || dragStart.current.id !== event.pointerId) return;
              endDrag();
            }}
            onPointerCancel={(event) => {
              if (!dragStart.current || dragStart.current.id !== event.pointerId) return;
              endDrag();
            }}
            onDoubleClick={resetWidth}
            onKeyDown={(event) => {
              if (event.altKey || event.ctrlKey || event.metaKey) return;
              const step = event.shiftKey ? 40 : 8;
              switch (event.key) {
                case "ArrowLeft":
                  applyResize(sidebarWidth - step, true);
                  break;
                case "ArrowRight":
                  applyResize(sidebarWidth + step, true);
                  break;
                case "Home":
                  applyResize(RAIL_WIDTH, true);
                  break;
                case "End":
                  applyResize(SIDEBAR_MAX, true);
                  break;
                case "Enter":
                  toggleFolded();
                  break;
                default:
                  return;
              }
              event.preventDefault();
              event.stopPropagation();
            }}
            className="group absolute top-0 -right-[13px] z-20 h-full w-6 cursor-col-resize touch-none outline-none"
          >
            <span
              className={`absolute top-1/2 left-1/2 h-10 w-[3px] -translate-x-1/2 -translate-y-1/2 rounded-full transition-[opacity,background-color] duration-150 ${
                dragging
                  ? "bg-white/50 opacity-100"
                  : "bg-white/35 opacity-0 group-hover:opacity-100 group-focus-visible:bg-white/80 group-focus-visible:opacity-100"
              }`}
            />
          </div>
        </div>

        <main className="relative min-w-0 flex-1 scroll-smooth overflow-y-auto overscroll-contain rounded-2xl border border-white/[0.06] bg-[#08090b]/55 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden">
          <div className="pointer-events-none absolute inset-x-0 top-0 h-[340px] overflow-hidden">
            <div className="absolute inset-0 bg-[radial-gradient(80%_90%_at_18%_0%,rgba(255,255,255,0.06)_0%,rgba(255,255,255,0)_64%)]" />
            <div className="absolute inset-0 bg-[linear-gradient(to_bottom,rgba(8,9,11,0)_0%,rgba(8,9,11,0.6)_62%,#08090b_100%)]" />
          </div>

          <div className="relative px-8 pt-8 pb-12">
            <section>
              <p className="text-[10.5px] tracking-[0.24em] text-white/30 uppercase">
                {greeting()}
              </p>
              <h1 className="mt-2 font-coolvetica text-[46px] leading-[0.98] font-light tracking-[-0.015em] text-white">
                {name}
              </h1>
              <p className="mt-3 max-w-[440px] text-[12.5px] leading-relaxed text-white/40">
                Search YouTube Music and play it here.
              </p>
            </section>

            <MusicPanel view={view} player={player} libraryVersion={libraryVersion} />
          </div>
        </main>

        <aside
          inert={!queueOpen}
          className={`absolute top-9 right-2.5 bottom-2.5 z-40 flex w-[310px] flex-col overflow-hidden rounded-2xl border border-white/[0.07] bg-[#08090b]/95 backdrop-blur-2xl transition-[transform,opacity] duration-[420ms] ease-lp ${
            queueOpen ? "translate-x-0 opacity-100" : "translate-x-[calc(100%+0.625rem)] opacity-0"
          }`}
        >
          <div className="flex h-14 flex-none items-center justify-between px-4">
            <div className="min-w-0">
              <div className="text-[10px] tracking-[0.2em] text-white/30 uppercase">Up next</div>
              <div className="truncate text-[13px] font-medium text-white/85">Queue</div>
            </div>
            <button
              type="button"
              onClick={() => setQueueOpen(false)}
              aria-label="Close queue"
              className={`${GHOST} size-8`}
            >
              <X size={14} />
            </button>
          </div>
          {player.queue.length === 0 ? (
            <div className="flex min-h-0 flex-1 flex-col items-center justify-center px-8 pb-10 text-center">
              <span className="grid size-11 place-items-center rounded-full border border-white/[0.07] bg-white/[0.03] text-white/30">
                <ListMusic size={17} strokeWidth={1.6} />
              </span>
              <p className="mt-3.5 text-[12.5px] leading-relaxed text-white/40">
                Nothing queued — songs you play will show up here.
              </p>
            </div>
          ) : (
            <ol className="min-h-0 flex-1 overflow-y-auto px-2 pb-3 [scrollbar-width:none]">
              {player.queue.map((track, i) => (
                <li key={`${track.id}-${i}`}>
                  <button
                    type="button"
                    onClick={() => player.playList(player.queue, i)}
                    className={`flex w-full items-center gap-2.5 rounded-xl px-2 py-1.5 text-left hover:bg-white/[0.05] ${
                      i === player.index ? "bg-white/[0.06]" : ""
                    }`}
                  >
                    <img
                      src={artwork(track.thumbnails, 60)}
                      alt=""
                      draggable={false}
                      className="size-9 flex-none rounded-[7px] bg-white/[0.04] object-cover"
                    />
                    <span className="min-w-0 flex-1">
                      <span className={`block truncate text-[12.5px] ${i === player.index ? "text-[#a78bfa]" : "text-white/85"}`}>
                        {track.title}
                      </span>
                      <span className="block truncate text-[11px] text-white/35">{artistNames(track)}</span>
                    </span>
                  </button>
                </li>
              ))}
            </ol>
          )}
        </aside>
      </div>

      <PlayerBar
        queueOpen={queueOpen}
        onToggleQueue={() => setQueueOpen((value) => !value)}
        player={player}
      />

      <div
        className="absolute inset-x-0 top-0 z-50 flex h-9 items-start justify-end"
        data-tauri-drag-region
      >
        <CaptionButtons />
      </div>
    </div>
  );
}
