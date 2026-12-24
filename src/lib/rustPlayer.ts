/**
 * The player written in Rust, with the same controls as an <audio> element, so the rest of the app
 * doesn't need to know which one is playing. A song it can't play goes to a real <audio> element.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { equalize, getEqualizer, headroom, onEqualizer } from "@/lib/equalizer";

type State = "empty" | "loading" | "waiting" | "playing" | "paused" | "ended" | "failed";
interface Status {
  deck: number;
  id: number;
  state: State;
  position: number;
  length: number | null;
  error: string | null;
}

const EVENTS = ["timeupdate", "loadedmetadata", "durationchange", "ended", "error", "playing"];
const decks: (RustAudio | undefined)[] = [];
let lastId = 0;
let listening = false;
// One at a time, so they arrive in the order they were given.
let line: Promise<unknown> = Promise.resolve();

/** Files on this PC come as links only the page can open. The player needs the path itself. */
const placeOf = (src: string) => {
  const file = /^(?:https?:\/\/asset\.localhost\/|asset:\/\/localhost\/)(.+)$/.exec(src);
  return file ? decodeURIComponent(file[1]) : src;
};

class RustAudio extends EventTarget {
  readonly dataset: Record<string, string> = {};
  preload = "";
  #link = "";
  #id = 0;
  #state: State = "empty";
  #paused = true;
  #position = 0;
  #at = 0;
  #duration = NaN;
  #volume = 1;
  #rate = 1;
  #seek: { to: number; at: number } | null = null;
  /** Plays the songs the Rust player can't. */
  #browser: HTMLAudioElement | null = null;
  #release: (() => void) | null = null;

  constructor(private deck: number) {
    super();
    this.#send({ do: "unload" });
  }

  #send(command: Record<string, unknown>) {
    line = line.then(() => invoke("player", { deck: this.deck, command })).catch((err) => console.warn("[Vira] Player:", err));
  }

  #tell(name: string) {
    this.dispatchEvent(new Event(name));
  }

  #dropBrowser() {
    const old = this.#browser;
    this.#browser = null;
    if (!old) return;
    old.pause();
    old.removeAttribute("src");
    old.load();
    this.#release?.();
  }

  get src() {
    return this.#link;
  }
  set src(link: string) {
    this.#dropBrowser();
    this.#link = link;
    this.#id = ++lastId;
    this.#state = "loading";
    this.#paused = true;
    this.#position = 0;
    this.#duration = NaN;
    this.#seek = null;
  }

  load() {
    if (this.#browser) return this.#browser.load();
    if (this.#link) this.#send({ do: "load", id: this.#id, from: placeOf(this.#link) });
    else this.#send({ do: "unload" });
  }

  removeAttribute(name: string) {
    if (name !== "src") return;
    this.src = "";
    this.#state = "empty";
  }

  get currentTime() {
    if (this.#browser) return this.#browser.currentTime;
    if (this.#seek) return this.#seek.to;
    const moved = this.#state === "playing" && !this.#paused ? ((performance.now() - this.#at) / 1000) * this.#rate : 0;
    return Math.min(this.#position + moved, this.#duration || Infinity);
  }
  set currentTime(to: number) {
    if (this.#browser) {
      this.#browser.currentTime = to;
      return;
    }
    if (to === 0 && this.#state === "loading" && !this.#seek) return;
    this.#seek = { to, at: performance.now() };
    if (this.#state === "ended") this.#state = "paused";
    this.#send({ do: "seek", to });
  }

  get duration() {
    return this.#browser ? this.#browser.duration : this.#duration;
  }
  get paused() {
    return this.#browser ? this.#browser.paused : this.#paused;
  }
  get ended() {
    return this.#browser ? this.#browser.ended : this.#state === "ended";
  }
  get seeking() {
    return this.#browser ? this.#browser.seeking : !!this.#seek && this.#state !== "loading";
  }
  get error() {
    return this.#browser?.error ?? null;
  }
  get readyState() {
    if (this.#browser) return this.#browser.readyState;
    return this.#state === "empty" || this.#state === "loading" ? 0 : this.#state === "waiting" ? 2 : 4;
  }

  get volume() {
    return this.#volume;
  }
  set volume(to: number) {
    if (this.#browser) this.#browser.volume = to;
    if (to === this.#volume) return;
    this.#volume = to;
    this.#send({ do: "volume", to });
  }
  get playbackRate() {
    return this.#rate;
  }
  set playbackRate(to: number) {
    if (this.#browser) this.#browser.playbackRate = to;
    if (to === this.#rate) return;
    this.#position = this.#seek ? this.#position : this.currentTime;
    this.#at = performance.now();
    this.#rate = to;
    this.#send({ do: "speed", to });
  }

  async play() {
    if (this.#browser) return this.#browser.play();
    if (!this.#link || !this.#paused) return;
    if (this.#state === "ended") this.currentTime = 0;
    this.#paused = false;
    this.#at = performance.now();
    this.#send({ do: "play" });
  }

  pause() {
    if (this.#browser) return this.#browser.pause();
    if (this.#paused) return;
    this.#position = this.#seek ? this.#position : this.currentTime;
    this.#paused = true;
    this.#send({ do: "pause" });
  }

  /** News from the Rust side. */
  hear(s: Status) {
    if (s.id !== this.#id || !this.#link || this.#browser) return;
    if (s.state === "failed") return this.#useBrowser(s.error);
    const before = this.#state;
    // Just after a seek, news from before it can still arrive.
    if (this.#seek && s.state !== "loading") {
      const there = Math.abs(s.position - this.#seek.to) < 1 && s.state !== "waiting";
      if (!there && performance.now() - this.#seek.at < 5000 && s.state !== "ended") return;
      this.#seek = null;
    }
    this.#state = s.state;
    this.#position = s.position;
    this.#at = performance.now();
    if (s.length && s.length !== this.#duration) {
      this.#duration = s.length;
      this.#tell("durationchange");
    }
    if (s.state === "ended") {
      this.#paused = true;
      return this.#tell("ended");
    }
    if (s.state !== "playing" || this.#paused) return;
    if (before !== "playing") this.#tell("playing");
    this.#tell("timeupdate");
  }

  #useBrowser(why: string | null) {
    console.warn("[Vira] The new player couldn't play this, so the browser's will:", why);
    const { currentTime, paused } = this;
    this.#send({ do: "unload" });
    const audio = new Audio();
    this.#browser = audio;
    this.#release = equalize(audio);
    for (const name of EVENTS) audio.addEventListener(name, () => audio === this.#browser && this.#tell(name));
    audio.volume = this.#volume;
    audio.src = this.#link;
    audio.playbackRate = this.#rate;
    audio.currentTime = currentTime;
    if (!paused) void audio.play().catch(() => {});
  }
}

export function rustAudio(deck: number): HTMLAudioElement {
  if (!listening) {
    listening = true;
    // Nothing is sent until the news can be heard.
    line = listen<Status>("player", ({ payload }) => decks[payload.deck]?.hear(payload));
    const tune = () => {
      const { on, bands } = getEqualizer();
      const command = { do: "equalizer", bands: on ? bands : bands.map(() => 0), gain: on ? headroom(bands) : 0 };
      line = line.then(() => invoke("player", { deck: 0, command })).catch((err) => console.warn("[Vira] Equalizer:", err));
    };
    tune();
    onEqualizer(tune);
  }
  const audio = new RustAudio(deck);
  decks[deck] = audio;
  return audio as unknown as HTMLAudioElement;
}
