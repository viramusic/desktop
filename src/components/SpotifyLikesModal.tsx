import { CheckCircle2, ExternalLink, FileUp } from "lucide-react";
import { useRef, useState } from "react";
import type { Track } from "@/types";
import { SpotifyIcon } from "@/components/Icons";
import Modal from "@/components/Modal";
import { openLink } from "@/lib/openLink";
import { readLikedFile, songKey } from "@/lib/spotifyLikes";

interface Props {
  open: boolean;
  liked: Track[];
  /** Adds songs to Liked songs. Throws if this device has no room for them. */
  onAdd: (tracks: Track[]) => void;
  onRemove: (ids: string[]) => void;
  onOpenLiked: () => void;
  onClose: () => void;
}

/** Spotify only lets five people sign in through a small app, so a transfer site does the sign-in. */
const CONNECT = "https://www.tunemymusic.com/transfer/spotify-to-file";

const count = (n: number) => `${n.toLocaleString()} ${n === 1 ? "song" : "songs"}`;

/** Brings Spotify Liked Songs over from a file, in one go. */
export default function SpotifyLikesModal({ open, liked, onAdd, onRemove, onOpenLiked, onClose }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState<{ fresh: Track[]; had: number; skipped: number } | null>(null);
  const [added, setAdded] = useState<string[] | null>(null);

  const close = () => {
    setError(null);
    setReady(null);
    setAdded(null);
    onClose();
  };
  const read = async (file?: File) => {
    if (!file || busy) return;
    setBusy(true);
    setError(null);
    try {
      const { tracks, skipped } = await readLikedFile(file);
      const have = new Set(liked.map(songKey));
      const ids = new Set(liked.map((t) => t.id));
      const fresh = tracks.filter((t) => !ids.has(t.id) && !have.has(songKey(t)));
      setReady({ fresh, had: tracks.length - fresh.length, skipped });
    } catch (err) {
      setError(err instanceof Error ? err.message : "Couldn't read that file.");
    } finally {
      setBusy(false);
    }
  };
  const add = () => {
    if (!ready) return;
    try {
      onAdd(ready.fresh);
      setAdded(ready.fresh.map((t) => t.id));
    } catch (err) {
      setError(err instanceof Error ? err.message : "Couldn't add those songs.");
    }
  };

  return (
    <Modal open={open} title={added ? "Liked songs added" : "Bring your Spotify Liked Songs"} onClose={close}>
      {added ? (
        <>
          <p className="flex items-center gap-2 text-[14px]"><CheckCircle2 size={18} className="text-accent" /> {count(added.length)} added to Liked songs.</p>
          <p className="mt-2 text-[13px] text-muted">Covers load on their own over the next few minutes.</p>
          <div className="mt-5 flex justify-end gap-2">
            <button className="btn" onClick={() => { onRemove(added); setAdded(null); setReady(null); }}>Undo</button>
            <button className="btn btn-accent" onClick={() => { close(); onOpenLiked(); }}>Open Liked songs</button>
          </div>
        </>
      ) : ready ? (
        <>
          <p className="text-[15px] font-medium">{ready.fresh.length ? `${count(ready.fresh.length)} to add` : "You already have all of these"}</p>
          {ready.had > 0 && ready.fresh.length > 0 && <p className="mt-1 text-[13px] text-muted">{count(ready.had)} already in your Liked songs.</p>}
          {ready.skipped > 0 && <p className="mt-1 text-[13px] text-muted">{count(ready.skipped)} skipped, with no name or artist in the file.</p>}
          {ready.fresh.length > 0 && (
            <ul className="mt-4 rounded-xl bg-surface p-3 text-[13px] space-y-1.5">
              {ready.fresh.slice(0, 5).map((t) => <li key={t.id} className="truncate">{t.title} <span className="text-muted">{t.artist}</span></li>)}
              {ready.fresh.length > 5 && <li className="text-muted">and {(ready.fresh.length - 5).toLocaleString()} more</li>}
            </ul>
          )}
          {error && <p role="alert" className="mt-3 text-[13px] text-danger">{error}</p>}
          <div className="mt-5 flex justify-end gap-2">
            <button className="btn" onClick={() => { setReady(null); setError(null); }}>Choose another file</button>
            {ready.fresh.length > 0 && <button className="btn btn-accent" onClick={add}>Add to Liked songs</button>}
          </div>
        </>
      ) : (
        <>
          <p className="text-[13px] text-muted">Log in to Spotify on TuneMyMusic, a separate site, and bring back your list.</p>
          <a href={CONNECT} target="_blank" rel="noreferrer" onClick={openLink} className="btn btn-accent mt-4 h-11 w-full gap-2">
            <SpotifyIcon size={17} /> Connect Spotify <ExternalLink size={14} />
          </a>
          <ol className="mt-4 list-decimal pl-5 space-y-2 text-[13px]">
            <li>Log in and pick only <b>Favorite Songs</b>. Those are your Liked Songs.</li>
            <li>Save them as a <b>CSV</b> file.</li>
            <li>Come back and choose that file.</li>
          </ol>
          <button type="button" disabled={busy} onClick={() => input.current?.click()} className="btn mt-4 h-11 w-full">
            <FileUp size={16} /> {busy ? "Reading…" : "Choose your file"}
          </button>
          <p className="mt-4 text-[13px]">
            <b>Didn't work? Use this method.</b> Ask for your Account data on <a href="https://www.spotify.com/account/privacy/" target="_blank" rel="noreferrer" onClick={openLink} className="underline underline-offset-2 hover:text-accent">Spotify's privacy page</a>, then choose the ZIP they send you here. It can take a few days.
          </p>
          <input ref={input} type="file" accept=".zip,.json,.csv" aria-label="Spotify file" className="hidden" onChange={(e) => { const f = e.target.files?.[0]; e.target.value = ""; void read(f); }} />
          {error && <p role="alert" className="mt-3 text-[13px] text-danger">{error}</p>}
          <p className="mt-4 text-[12px] text-muted">Vira reads your file on this device and doesn't send it anywhere. Liked songs stay on this device.</p>
        </>
      )}
    </Modal>
  );
}
