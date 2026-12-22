import { useEffect, useRef } from "react";
import type { Track } from "@/types";
import { getTime } from "@/lib/clock";
import { isTauri, mediaUrl } from "@/lib/utils";

interface Options {
  track: Track | null;
  isPlaying: boolean;
  duration: number;
  /** The page plays nothing itself, so Windows is told what's playing directly. */
  native: boolean;
  onPlay: () => void;
  onPause: () => void;
  onNext: () => void;
  onPrev: () => void;
  onSeek: (time: number) => void;
}

/**
 * Tells the system what's playing, so the phone's lock screen, notification shade, headphone buttons,
 * and the media keys and pop-up on Windows show the song, artist and cover and can control it.
 */
export function useMediaSession({ track, isPlaying, duration, native, onPlay, onPause, onNext, onPrev, onSeek }: Options) {
  const live = useRef({ onPlay, onPause, onNext, onPrev, onSeek, duration });
  live.current = { onPlay, onPause, onNext, onPrev, onSeek, duration };
  const supported = typeof navigator !== "undefined" && "mediaSession" in navigator;

  // Windows taskbar: Previous, Play/Pause and Next under the preview when hovering Vira's icon.
  useEffect(() => {
    if (!isTauri()) return;
    let off: (() => void) | undefined;
    let gone = false;
    void import("@tauri-apps/api/event").then(({ listen }) =>
      listen<string>("thumb-button", ({ payload }) => {
        const l = live.current;
        if (payload === "prev") l.onPrev();
        else if (payload === "next") l.onNext();
        else if (payload === "play") l.onPlay();
        else if (payload === "pause") l.onPause();
        else if (payload.startsWith("seek:")) l.onSeek(Number(payload.slice(5)) || 0);
        else if (payload === "toggle") (playingRef.current ? l.onPause : l.onPlay)();
      }).then((u) => (gone ? u() : (off = u))),
    );
    return () => {
      gone = true;
      off?.();
    };
  }, []);
  const playingRef = useRef(isPlaying);
  playingRef.current = isPlaying;
  useEffect(() => {
    if (!isTauri()) return;
    void import("@tauri-apps/api/core").then(({ invoke }) => invoke("set_thumb_playing", { playing: isPlaying }).catch(() => {}));
  }, [isPlaying]);

  useEffect(() => {
    if (!isTauri() || !native || !track) return;
    const update = () => {
      const cover = track.cover && !track.cover.startsWith("data:") ? mediaUrl(track.cover) : "";
      const song = { title: track.title, artist: track.artist, cover: /^https?:/.test(cover) ? cover : "", duration, position: getTime(), playing: isPlaying };
      void import("@tauri-apps/api/core").then(({ invoke }) => invoke("set_now_playing", { song }).catch(() => {}));
    };
    update();
    const timer = isPlaying ? window.setInterval(update, 15_000) : 0;
    return () => window.clearInterval(timer);
  }, [native, track?.id, track?.title, track?.artist, track?.cover, isPlaying, duration]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (!isTauri() || !native) return;
    return () => void import("@tauri-apps/api/core").then(({ invoke }) => invoke("set_now_playing", { song: null }).catch(() => {}));
  }, [native, !track]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!supported) return;
    const ms = navigator.mediaSession;
    const handlers: [MediaSessionAction, MediaSessionActionHandler][] = [
      ["play", () => live.current.onPlay()],
      ["pause", () => live.current.onPause()],
      ["nexttrack", () => live.current.onNext()],
      ["previoustrack", () => live.current.onPrev()],
      ["seekto", (d) => d.seekTime != null && live.current.onSeek(d.seekTime)],
      ["seekbackward", (d) => live.current.onSeek(Math.max(0, getTime() - (d.seekOffset || 10)))],
      ["seekforward", (d) => live.current.onSeek(Math.min(live.current.duration || Infinity, getTime() + (d.seekOffset || 10)))],
    ];
    for (const [action, handler] of handlers) {
      try {
        ms.setActionHandler(action, handler);
      } catch {
        // Some browsers don't offer every action.
      }
    }
    return () => {
      for (const [action] of handlers) {
        try {
          ms.setActionHandler(action, null);
        } catch {
          // ignore
        }
      }
    };
  }, [supported]);

  useEffect(() => {
    if (!supported) return;
    if (!track) {
      navigator.mediaSession.metadata = null;
      return;
    }
    const cover = track.cover && !track.cover.startsWith("data:") ? mediaUrl(track.cover) : "";
    navigator.mediaSession.metadata = new MediaMetadata({
      title: track.title,
      artist: track.artist,
      album: track.album && track.album !== "Unknown Album" ? track.album : "",
      artwork: cover ? [{ src: cover, sizes: "512x512" }] : [],
    });
  }, [supported, track?.id, track?.title, track?.artist, track?.cover]); // eslint-disable-line react-hooks/exhaustive-deps

  useEffect(() => {
    if (!supported) return;
    navigator.mediaSession.playbackState = track ? (isPlaying ? "playing" : "paused") : "none";
  }, [supported, track, isPlaying]);

  // The lock screen's progress bar: refreshed on play, pause, seek and new songs, and it runs on by itself in between.
  useEffect(() => {
    if (!supported || !track || !duration || !navigator.mediaSession.setPositionState) return;
    const update = () => {
      try {
        navigator.mediaSession.setPositionState({ duration, position: Math.min(getTime(), duration), playbackRate: 1 });
      } catch {
        // a position past the end, while a song changes
      }
    };
    update();
    const timer = window.setInterval(update, 15_000);
    return () => window.clearInterval(timer);
  }, [supported, track?.id, isPlaying, duration]); // eslint-disable-line react-hooks/exhaustive-deps
}
