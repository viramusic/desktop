import { invoke } from "@tauri-apps/api/core";
import { isTauri } from "@/lib/utils";

export type CatalogArtist = { id: number; name: string; image: string };
export type CatalogAlbum = { id: number; title: string; cover: string; kind: string; artist: CatalogArtist };
export type CatalogResults = { artists: CatalogArtist[]; albums: CatalogAlbum[] };

const plain = (s: string) => s.normalize("NFD").toLowerCase().replace(/[^\p{L}\p{N} ]+/gu, "").replace(/\s+/g, " ").trim();

/** Artists and albums matching a search. */
export async function searchCatalog(query: string): Promise<CatalogResults> {
  if (!isTauri()) return { artists: [], albums: [] };
  return tidy(query, await invoke<CatalogResults>("search_catalog", { query }));
}

/** The catalog adds similar artists after the ones asked for, and lists some albums twice. */
export function tidy(query: string, found: CatalogResults): CatalogResults {
  const q = plain(query);
  const named = found.artists.filter((a) => {
    const name = plain(a.name);
    return name && (name.includes(q) || ` ${q} `.includes(` ${name} `));
  });
  const seen = new Set<string>();
  const albums = found.albums.filter((a) => {
    const key = `${plain(a.title)}|${a.artist.id}`;
    return !seen.has(key) && !!seen.add(key);
  });
  // With a misspelled name nothing matches exactly, but the first one is usually right.
  return { artists: named.length ? named : found.artists.slice(0, 1), albums };
}
