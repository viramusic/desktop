import { useEffect, useRef } from "react";
import type { Track } from "@/types";
import { splitArtists } from "@/lib/artists";
import { searchJamendoTracks } from "@/lib/viraApi";

/**
 * Finds covers for likes that came from Spotify without one. Spotify's public embed info knows the cover for a
 * song's exact id and needs no sign-in. Songs with no usable id are looked up by name through Vira's search.
 */

export type Found = Partial<Pick<Track, "cover" | "duration">>;

const AT_ONCE = 4;
const MAX_SEARCHES = 200;
const wait = (ms: number) => new Promise((done) => setTimeout(done, ms));
/** Title without "(feat. …)", "- Remastered 2011" and punctuation. */
const plain = (s: string) => s.toLowerCase().replace(/\s*[([].*$|\s+-\s.*$/g, "").replace(/[^\p{L}\p{N}]+/gu, "") || s.toLowerCase();

/** The cover for a Spotify id, null if Spotify doesn't know it, or "stop" when it asks us to slow down. */
async function fromSpotify(id: string): Promise<string | null | "stop"> {
  const res = await fetch(`https://open.spotify.com/oembed?url=spotify:track:${id}`, { signal: AbortSignal.timeout(10_000) });
  if (res.status === 429 || res.status >= 500) return "stop";
  if (!res.ok) return null;
  const image = String((await res.json())?.thumbnail_url ?? "").match(/\/image\/([0-9a-f]{40})$/)?.[1];
  // The same picture at 640 pixels; lists ask for the 300 pixel one.
  return image ? `https://i.scdn.co/image/${image.replace(/^ab67616d00001e02/, "ab67616d0000b273")}` : null;
}

async function fromSearch(track: Track): Promise<Found | null> {
  const artist = splitArtists(track.artist)[0] ?? track.artist;
  const hits = await searchJamendoTracks(`${track.title} ${artist}`, 5);
  const hit = hits.find((h) => h.cover && plain(h.title) === plain(track.title) && plain(h.artist).includes(plain(artist)));
  return hit ? { cover: hit.cover, duration: hit.duration } : null;
}

export function useMissingCovers(tracks: Track[], onFound: (found: Record<string, Found>) => void) {
  const latest = useRef({ tracks, onFound });
  latest.current = { tracks, onFound };
  const tried = useRef(new Set<string>());
  const searches = useRef(0);
  const busy = useRef(false);
  const missing = tracks.filter((t) => !t.cover && t.provider === "spotify" && !tried.current.has(t.id)).length;

  useEffect(() => {
    if (!missing || busy.current) return;
    busy.current = true;
    let batch: Record<string, Found> = {};
    // Saved in groups, so a long list isn't redrawn for every cover.
    const flush = () => {
      if (Object.keys(batch).length) latest.current.onFound(batch);
      batch = {};
    };
    const timer = window.setInterval(flush, 1500);
    const byName: Track[] = [];
    const next = () => latest.current.tracks.find((t) => !t.cover && t.provider === "spotify" && !tried.current.has(t.id));
    let pause = 0;

    const worker = async () => {
      for (let track = next(); track; track = next()) {
        tried.current.add(track.id);
        const id = track.id.match(/^spotify:track:([A-Za-z0-9]{22})$/)?.[1];
        if (!id) {
          byName.push(track);
          continue;
        }
        const cover = await fromSpotify(id).catch(() => "stop" as const);
        if (cover === "stop") {
          // Offline or too fast. Wait, then try this song again; after a few times, leave the rest for the next start.
          if (++pause > 6) return;
          await wait(5000 * pause);
          tried.current.delete(track.id);
        } else if (cover) batch[track.id] = { cover };
        else byName.push(track);
      }
    };

    void Promise.all(Array.from({ length: AT_ONCE }, worker))
      .then(async () => {
        for (const track of byName) {
          if (searches.current++ >= MAX_SEARCHES) break;
          const found = await fromSearch(track).catch(() => null);
          if (found) batch[track.id] = found;
          await wait(300);
        }
      })
      .finally(() => {
        window.clearInterval(timer);
        busy.current = false;
        flush();
      });
  }, [missing]);
}
