import { useCallback, useState } from "react";
import type { AuthUser } from "@/lib/auth";

export const PROFILE_MODULES = ["topTracks", "topArtists", "recent", "playlists", "nowPlaying"] as const;
export type ProfileModule = (typeof PROFILE_MODULES)[number];

type StoredProfile = { displayName?: string; shown?: ProfileModule[] };

const keyFor = (email?: string | null) => `vira.profile.v1.${(email || "guest").toLowerCase()}`;

function load(email?: string | null): StoredProfile {
  try {
    return JSON.parse(localStorage.getItem(keyFor(email)) || "{}");
  } catch {
    return {};
  }
}

export function saveProfile(email: string | null | undefined, patch: StoredProfile) {
  localStorage.setItem(keyFor(email), JSON.stringify({ ...load(email), ...patch }));
}

/** Display name and profile layout. The API has no fields for these, so they live on this device. */
export function useProfile(user: AuthUser | null) {
  const [stored, setStored] = useState(() => load(user?.email));
  const update = useCallback(
    (patch: StoredProfile) => {
      saveProfile(user?.email, patch);
      setStored((s) => ({ ...s, ...patch }));
    },
    [user?.email],
  );
  const handle = user?.name || "listener";
  const displayName = stored.displayName?.trim() || handle;
  return {
    handle,
    displayName,
    initial: displayName.slice(0, 1).toUpperCase(),
    shown: (stored.shown ?? []).filter((m) => PROFILE_MODULES.includes(m)),
    update,
  };
}

export type Profile = ReturnType<typeof useProfile>;
