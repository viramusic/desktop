import type { Track } from "@/types";

/**
 * Reads someone's Spotify Liked Songs from a file, on this device. Spotify limits sign-in to five people for
 * small apps, and a playlist link only gives the first 100 songs, so a file is the only way to get them all.
 * Takes the ZIP or YourLibrary.json from Spotify's "Download your data" page, or a CSV from an export tool.
 */

const MAX_FILE = 60 * 1024 * 1024;
const MAX_TEXT = 40 * 1024 * 1024;
const NOT_FOUND = "There are no liked songs in that file. Choose the ZIP from Spotify, or the YourLibrary.json inside it.";

export type LikedFile = { tracks: Track[]; skipped: number };

const text = (value: unknown) => (typeof value === "string" ? value.trim() : "");

/** The same song from two places has different ids, so songs are compared by name. */
export const songKey = (t: Pick<Track, "title" | "artist">) =>
  `${t.title}__${t.artist.split(/[,;&]/)[0]}`.toLowerCase().replace(/\s+/g, " ").trim();

function toTrack(title: string, artist: string, album: string, uri: string, more: Partial<Track> = {}): Track | null {
  const id = uri.match(/^(?:spotify:track:|https:\/\/open\.spotify\.com\/track\/)?([A-Za-z0-9]{22})(?:\?|$)/)?.[1];
  if (!title || !artist) return null;
  return {
    id: id ? `spotify:track:${id}` : `spotify:name:${songKey({ title, artist })}`,
    title,
    artist,
    album: album || "Unknown Album",
    duration: 0,
    cover: "",
    provider: "spotify",
    ...(id ? { sourceUrl: `https://open.spotify.com/track/${id}` } : {}),
    ...more,
  };
}

function fromJson(source: string): (Track | null)[] {
  let data: any;
  try {
    data = JSON.parse(source);
  } catch {
    throw new Error("That file is damaged or isn't from Spotify. Download it again and try once more.");
  }
  if (!Array.isArray(data?.tracks)) throw new Error(NOT_FOUND);
  return data.tracks.map((t: any) => toTrack(text(t?.track), text(t?.artist), text(t?.album), text(t?.uri)));
}

/** Rows of a CSV file. Names can hold commas, quotes and line breaks. */
function csvRows(source: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let cell = "";
  let quoted = false;
  for (let i = 0; i < source.length; i++) {
    const c = source[i];
    if (quoted) {
      if (c !== '"') cell += c;
      else if (source[i + 1] === '"') { cell += '"'; i++; }
      else quoted = false;
    } else if (c === '"') quoted = true;
    else if (c === ",") { row.push(cell); cell = ""; }
    else if (c === "\n" || c === "\r") {
      if (c === "\r" && source[i + 1] === "\n") i++;
      row.push(cell);
      if (row.some(Boolean)) rows.push(row);
      row = [];
      cell = "";
    } else cell += c;
  }
  row.push(cell);
  if (row.some(Boolean)) rows.push(row);
  return rows;
}

function fromCsv(source: string): (Track | null)[] {
  const [head = [], ...rows] = csvRows(source);
  const names = head.map((h) => h.trim().toLowerCase().replace(/[\u2013\u2014]/g, "-"));
  const column = (...wanted: string[]) => names.findIndex((n) => wanted.includes(n));
  const title = column("track name", "title", "name", "song");
  const artist = column("artist name(s)", "artist name", "artist", "artists");
  if (title < 0 || artist < 0) throw new Error("That CSV needs a column for the song name and one for the artist.");
  const album = column("album name", "album");
  const uri = column("track uri", "spotify uri", "uri", "spotify id", "spotify track id", "spotify - id");
  const ms = column("track duration (ms)", "duration (ms)");
  const image = column("album image url");
  const isrc = column("isrc", "track isrc");
  const at = (row: string[], i: number) => (i < 0 ? "" : text(row[i]));
  // An export can hold playlists next to the likes. When it says which rows are likes, only those count.
  const kind = column("type");
  const likes = rows.filter((row) => /^(favou?rites?|liked)/i.test(at(row, kind)));
  return (likes.length ? likes : rows).map((row) => {
    const cover = at(row, image);
    return toTrack(at(row, title), at(row, artist).replace(/\s*;\s*/g, ", "), at(row, album), at(row, uri), {
      duration: Math.round(Number(at(row, ms)) / 1000) || 0,
      cover: cover.startsWith("https://") ? cover : "",
      ...(at(row, isrc) ? { isrc: at(row, isrc) } : {}),
    });
  });
}

/** Unpacks one entry, stopping if it turns out far bigger than any real library. */
async function inflate(data: Uint8Array): Promise<Uint8Array> {
  const reader = new Blob([data as BlobPart]).stream().pipeThrough(new DecompressionStream("deflate-raw")).getReader();
  const parts: Uint8Array[] = [];
  let size = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    size += value.length;
    if (size > MAX_TEXT) {
      await reader.cancel();
      throw new Error("That file is too big.");
    }
    parts.push(value);
  }
  return new Uint8Array(await new Blob(parts as BlobPart[]).arrayBuffer());
}

/** YourLibrary.json from Spotify's ZIP, found through the list of files at its end. */
async function libraryInZip(bytes: Uint8Array): Promise<string> {
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  let end = bytes.length - 22;
  while (end >= 0 && end > bytes.length - 66_000 && view.getUint32(end, true) !== 0x06054b50) end--;
  if (end < 0 || view.getUint32(end, true) !== 0x06054b50) throw new Error("That ZIP is damaged. Download it from Spotify again.");
  let at = view.getUint32(end + 16, true);
  for (let n = view.getUint16(end + 10, true); n > 0 && at + 46 <= bytes.length; n--) {
    const nameLength = view.getUint16(at + 28, true);
    const name = new TextDecoder().decode(bytes.subarray(at + 46, at + 46 + nameLength));
    if (/(^|\/)YourLibrary\d*\.json$/i.test(name)) {
      const method = view.getUint16(at + 10, true);
      const size = view.getUint32(at + 20, true);
      const local = view.getUint32(at + 42, true);
      const start = local + 30 + view.getUint16(local + 26, true) + view.getUint16(local + 28, true);
      const data = bytes.subarray(start, start + size);
      if (method !== 0 && method !== 8) throw new Error("That ZIP can't be opened here. Unzip it and choose YourLibrary.json.");
      return new TextDecoder().decode(method === 8 ? await inflate(data) : data);
    }
    at += 46 + nameLength + view.getUint16(at + 30, true) + view.getUint16(at + 32, true);
  }
  throw new Error("Your liked songs aren't in that ZIP. On Spotify's page, ask for “Account data”.");
}

export async function readLikedFile(file: Blob): Promise<LikedFile> {
  if (file.size > MAX_FILE) throw new Error("That file is too big.");
  const bytes = new Uint8Array(await file.arrayBuffer());
  const zipped = bytes[0] === 0x50 && bytes[1] === 0x4b;
  let found: (Track | null)[];
  try {
    const source = (zipped ? await libraryInZip(bytes) : new TextDecoder().decode(bytes)).replace(/^\uFEFF/, "");
    found = /^\s*[{[]/.test(source) ? fromJson(source) : fromCsv(source);
  } catch (err) {
    if (err instanceof RangeError || err instanceof TypeError) throw new Error("That file is damaged. Download it from Spotify again.");
    throw err;
  }
  const seen = new Set<string>();
  const tracks = found.filter((t): t is Track => !!t && !seen.has(t.id) && !!seen.add(t.id));
  if (tracks.length === 0) throw new Error(NOT_FOUND);
  return { tracks, skipped: found.filter((t) => !t).length };
}
