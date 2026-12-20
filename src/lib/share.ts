import type { Track } from "@/types";
import { apiFetch, mapSavedPlaylistToUi, mapTrack, type SavedPlaylist } from "@/lib/viraApi";

/** The page that opens the app. Set VITE_VIRA_LINK_BASE to use another one. */
const LINK_BASE = ((import.meta as any).env?.VITE_VIRA_LINK_BASE || "https://link.vira.wtf").replace(/\/+$/, "");

const IDS = { track: /^[\w-]{11}$/, playlist: /^[a-z0-9]{20,40}$/ };
export type SharedLink = { type: "track" | "playlist"; id: string };

export const linkFor = ({ type, id }: SharedLink) => `${LINK_BASE}/${type}?id=${encodeURIComponent(id)}`;

/** Links can come from anywhere, so accept only the two known kinds with a well-formed id. */
export function parseLink(url: string): SharedLink | null {
  const m = url.match(/^vira:\/\/(track|playlist)\/?\?id=([\w-]+)$/);
  if (!m) return null;
  const type = m[1] as SharedLink["type"];
  return IDS[type].test(m[2]) ? { type, id: m[2] } : null;
}

/** The song's YouTube id, or null if it has none (such as files on this PC). */
export function youtubeId(track: Track): string | null {
  const fromUrl = track.sourceUrl?.match(/(?:youtu\.be\/|youtube\.com\/watch\?(?:.*&)?v=)([\w-]{11})/)?.[1];
  return fromUrl ?? (track.sourceUrl ? null : track.id.match(/^lavalink:([\w-]{11})$/)?.[1] ?? null);
}

export async function loadSharedTrack(id: string): Promise<Track> {
  return mapTrack((await apiFetch<{ item: any }>(`/api/v1/share/tracks/${id}`)).item);
}

export async function loadSharedPlaylist(id: string) {
  const json = await apiFetch<{ playlist: SavedPlaylist; owner: string }>(`/api/v1/share/playlists/${id}`);
  return { ...mapSavedPlaylistToUi(json.playlist), owner: json.owner };
}
export type SharedPlaylist = Awaited<ReturnType<typeof loadSharedPlaylist>>;
