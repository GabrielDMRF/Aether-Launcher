import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { invoke } from "@tauri-apps/api/core";

type PetNeeds = {
  hunger: number;
  thirst: number;
  energy: number;
  happiness: number;
};

type AnimationDefinition = {
  file: string;
  frames: number;
  fps: number;
  loop: boolean;
};

type AnimationManifest = {
  frame_width: number;
  frame_height: number;
  ground_y: number;
  animations: Record<string, AnimationDefinition>;
};

type StoredBrowserPetState = {
  needs: PetNeeds;
  lastUpdatedAt: number;
};

const defaultNeeds: PetNeeds = {
  hunger: 100,
  thirst: 100,
  energy: 100,
  happiness: 100,
};
const browserStateKey = "aether.artemis-state";
const scale = 2;
const playbackSpeed = 0.75;
const ambientAnimations = [
  "idle",
  "sit",
  "groom",
  "stretch",
  "meow",
  "happy",
  "play",
  "jump",
  "climb",
  "walk",
  "eat",
  "drink",
  "sleep",
] as const;
type PetView = "play" | "instances" | "explore" | "instance" | "news" | "notifications" | "screenshots" | "profile" | "settings";

const viewLanes: Record<PetView, number> = {
  play: 0.76,
  instances: 0.22,
  explore: 0.72,
  instance: 0.2,
  news: 0.24,
  notifications: 0.25,
  screenshots: 0.74,
  profile: 0.75,
  settings: 0.25,
};

function isPetNeeds(value: unknown): value is PetNeeds {
  if (!value || typeof value !== "object") return false;
  const needs = value as Record<string, unknown>;
  return ["hunger", "thirst", "energy", "happiness"].every(
    (key) => typeof needs[key] === "number" && Number.isFinite(needs[key]),
  );
}

function isAnimationManifest(value: unknown): value is AnimationManifest {
  if (!value || typeof value !== "object") return false;
  const manifest = value as Record<string, unknown>;
  const animations = manifest.animations;
  if (
    typeof manifest.frame_width !== "number"
    || typeof manifest.frame_height !== "number"
    || typeof manifest.ground_y !== "number"
    || !animations
    || typeof animations !== "object"
  ) return false;
  return Object.values(animations).every((animation) => {
    if (!animation || typeof animation !== "object") return false;
    const definition = animation as Record<string, unknown>;
    return typeof definition.file === "string"
      && typeof definition.frames === "number"
      && definition.frames > 0
      && typeof definition.fps === "number"
      && definition.fps > 0
      && typeof definition.loop === "boolean";
  });
}

function decayBrowserNeeds(state: StoredBrowserPetState, now: number): PetNeeds {
  const hoursAway = Math.max(0, now - state.lastUpdatedAt) / 3_600_000;
  return {
    hunger: Math.max(0, state.needs.hunger - 4 * hoursAway),
    thirst: Math.max(0, state.needs.thirst - 6 * hoursAway),
    energy: Math.max(0, state.needs.energy - 2 * hoursAway),
    happiness: Math.max(0, state.needs.happiness - 3 * hoursAway),
  };
}

function loadBrowserNeeds(): PetNeeds {
  const saved = window.localStorage.getItem(browserStateKey);
  if (!saved) return defaultNeeds;
  const state: unknown = JSON.parse(saved);
  if (
    !state
    || typeof state !== "object"
    || !("needs" in state)
    || !("lastUpdatedAt" in state)
    || !isPetNeeds(state.needs)
    || typeof state.lastUpdatedAt !== "number"
    || !Number.isFinite(state.lastUpdatedAt)
  ) {
    throw new Error("El estado local de Artemis no tiene un formato válido.");
  }
  return decayBrowserNeeds(state as StoredBrowserPetState, Date.now());
}

async function loadNeeds(): Promise<PetNeeds> {
  if ("__TAURI_INTERNALS__" in window) {
    return invoke<PetNeeds>("load_pet_needs");
  }
  return loadBrowserNeeds();
}

async function saveNeeds(needs: PetNeeds): Promise<void> {
  if ("__TAURI_INTERNALS__" in window) {
    await invoke<PetNeeds>("save_pet_needs", { needs });
    return;
  }
  const state: StoredBrowserPetState = { needs, lastUpdatedAt: Date.now() };
  window.localStorage.setItem(browserStateKey, JSON.stringify(state));
}

function errorText(reason: unknown): string {
  return reason instanceof Error ? reason.message : String(reason);
}

export function ArtemisPet({
  busy,
  progress,
  reducedMotion,
  activeView,
  onError,
}: {
  busy: boolean;
  progress: number | null;
  reducedMotion: boolean;
  activeView: PetView;
  onError: (message: string) => void;
}) {
  const [manifest, setManifest] = useState<AnimationManifest | null>(null);
  const [needs, setNeeds] = useState(defaultNeeds);
  const [ready, setReady] = useState(false);
  const [animationName, setAnimationName] = useState("idle");
  const [frame, setFrame] = useState(0);
  const [screenSequenceActive, setScreenSequenceActive] = useState(false);
  const [sleeping, setSleeping] = useState(false);
  const [sitting, setSitting] = useState(false);
  const [position, setPosition] = useState(() => ({
    x: Math.max(12, window.innerWidth * viewLanes[activeView]),
    y: window.innerHeight - 34 - 44 * scale,
  }));
  const [direction, setDirection] = useState(1);
  const needsRef = useRef(needs);
  const activityIndexRef = useRef(0);
  const positionRef = useRef(position);
  const spriteRef = useRef<HTMLDivElement>(null);
  const sleepingRef = useRef(false);

  useEffect(() => {
    needsRef.current = needs;
  }, [needs]);

  function getGroundZone() {
    const width = (manifest?.frame_width ?? 64) * scale;
    const groundY = (manifest?.ground_y ?? 44) * scale;
    const mainPanel = document.querySelector(".main-panel")?.getBoundingClientRect();
    const minX = Math.max(12, (mainPanel?.left ?? 12) + 16);
    const maxX = Math.max(
      minX,
      Math.min(window.innerWidth - width - 12, (mainPanel?.right ?? window.innerWidth) - width - 16),
    );
    return {
      minX,
      maxX,
      y: Math.max(84, window.innerHeight - 34 - groundY),
    };
  }

  function getProgressPosition(progressValue: number): { x: number; y: number } | null {
    const track = document.querySelector(".progress-track")?.getBoundingClientRect();
    if (!track || track.width <= 0) return null;
    const width = (manifest?.frame_width ?? 64) * scale;
    const groundY = (manifest?.ground_y ?? 44) * scale;
    const x = track.left + Math.max(0, Math.min(1, progressValue)) * Math.max(0, track.width - width);
    return { x, y: Math.max(84, track.bottom - groundY) };
  }

  function getPlayButtonPosition(): { x: number; y: number } | null {
    const button = document.querySelector(".game-actions .play-button")?.getBoundingClientRect();
    if (!button) return null;
    const zone = getGroundZone();
    const width = (manifest?.frame_width ?? 64) * scale;
    const groundY = (manifest?.ground_y ?? 44) * scale;
    return {
      x: Math.max(zone.minX, Math.min(zone.maxX, button.left - width - 8)),
      y: Math.max(84, button.bottom - groundY),
    };
  }

  function preferredGroundPosition() {
    if (busy && progress !== null) {
      const progressPosition = getProgressPosition(progress);
      if (progressPosition) return progressPosition;
    }
    if (activeView === "play" && sitting) {
      const playButtonPosition = getPlayButtonPosition();
      if (playButtonPosition) return playButtonPosition;
    }
    const zone = getGroundZone();
    return {
      x: zone.minX + (zone.maxX - zone.minX) * viewLanes[activeView],
      y: zone.y,
    };
  }

  function moveTo(next: { x: number; y: number }) {
    positionRef.current = next;
    setPosition(next);
  }

  function randomPosition() {
    const zone = getGroundZone();
    return {
      x: zone.minX + Math.random() * (zone.maxX - zone.minX),
      y: zone.y,
    };
  }

  function pet() {
    if (!manifest) return;
    sleepingRef.current = false;
    setSleeping(false);
    setSitting(false);
    setNeeds((current) => ({ ...current, happiness: Math.min(100, current.happiness + 8) }));
    setAnimationName(Math.random() < 0.25 ? "meow" : "happy");
  }

  function startScreenSequence() {
    if (!manifest || reducedMotion || busy || screenSequenceActive) return;
    setScreenSequenceActive(true);
    setAnimationName("screen_leap");
  }

  useEffect(() => {
    let cancelled = false;
    async function initialize() {
      const response = await fetch("/pet/animations.json");
      if (!response.ok) throw new Error(`No se pudo cargar el catálogo de animaciones (${response.status}).`);
      const data: unknown = await response.json();
      if (!isAnimationManifest(data)) throw new Error("El catálogo de animaciones de Artemis no es válido.");
      const loadedNeeds = await loadNeeds();
      if (cancelled) return;
      setManifest(data);
      setNeeds(loadedNeeds);
      setReady(true);
    }
    void initialize().catch((reason: unknown) => {
      if (!cancelled) onError(`Artemis: ${errorText(reason)}`);
    });
    return () => {
      cancelled = true;
    };
  }, [onError]);

  useEffect(() => {
    function alignToGround() {
      if (!screenSequenceActive && !sleeping) moveTo(preferredGroundPosition());
    }
    alignToGround();
    window.addEventListener("resize", alignToGround);
    window.addEventListener("scroll", alignToGround, true);
    return () => {
      window.removeEventListener("resize", alignToGround);
      window.removeEventListener("scroll", alignToGround, true);
    };
  }, [activeView, busy, progress, sitting, manifest, screenSequenceActive, sleeping]);

  useEffect(() => {
    if (!manifest || reducedMotion || busy || screenSequenceActive || sleeping || sitting) return;
    const target = preferredGroundPosition();
    setDirection(target.x < positionRef.current.x ? -1 : 1);
    moveTo(target);
    setAnimationName("walk");
    const timer = window.setTimeout(() => setAnimationName("idle"), 2_600);
    return () => window.clearTimeout(timer);
  }, [activeView, busy, manifest, reducedMotion, screenSequenceActive, sitting, sleeping]);

  useEffect(() => {
    if (!ready) return;
    let timer = 0;
    const scheduleSleep = () => {
      window.clearTimeout(timer);
      timer = window.setTimeout(() => {
        sleepingRef.current = true;
        setSleeping(true);
        setSitting(false);
        setAnimationName("sleep");
      }, 60_000);
    };
    const registerActivity = () => {
      scheduleSleep();
      if (sleepingRef.current) {
        sleepingRef.current = false;
        setSleeping(false);
        setAnimationName("idle");
      }
    };
    const events: Array<keyof WindowEventMap> = ["pointerdown", "pointermove", "keydown", "wheel", "touchstart"];
    for (const event of events) window.addEventListener(event, registerActivity, { passive: true });
    scheduleSleep();
    return () => {
      window.clearTimeout(timer);
      for (const event of events) window.removeEventListener(event, registerActivity);
    };
  }, [ready]);

  useEffect(() => {
    if (!ready) return;
    const timer = window.setInterval(() => {
      setNeeds((current) => ({
        hunger: Math.max(0, current.hunger - 4 / 60),
        thirst: Math.max(0, current.thirst - 6 / 60),
        energy: Math.max(0, current.energy - 2 / 60),
        happiness: Math.max(0, current.happiness - 3 / 60),
      }));
    }, 60_000);
    return () => window.clearInterval(timer);
  }, [ready]);

  useEffect(() => {
    if (!ready) return;
    void saveNeeds(needs).catch((reason: unknown) => onError(`Artemis: ${errorText(reason)}`));
  }, [needs, onError, ready]);

  useEffect(() => {
    if (!manifest || reducedMotion || busy || screenSequenceActive || sleeping || sitting) return;
    let timer = 0;
    let actionTimer = 0;
    let stopped = false;
    const scheduleNext = () => {
      timer = window.setTimeout(() => {
        if (stopped) return;
        const currentNeeds = needsRef.current;
        let next: string;
        let recovery: Partial<PetNeeds> = {};
        let recoveryDelay = 6_000;
        if (currentNeeds.hunger < 25) {
          next = "eat";
          recovery = { hunger: Math.min(100 - currentNeeds.hunger, 28) };
        } else if (currentNeeds.thirst < 25) {
          next = "drink";
          recovery = { thirst: Math.min(100 - currentNeeds.thirst, 32) };
        } else if (currentNeeds.energy < 25) {
          next = "sleep";
          recovery = { energy: Math.min(100 - currentNeeds.energy, 24) };
          recoveryDelay = 12_000;
        } else if (currentNeeds.happiness < 30) {
          next = "play";
          recovery = { happiness: Math.min(100 - currentNeeds.happiness, 25) };
          recoveryDelay = 8_000;
        } else {
          const activities = ambientAnimations
            .filter((name) => manifest.animations[name]);
          next = activities[activityIndexRef.current % activities.length] ?? "idle";
          activityIndexRef.current += 1;
          if (next === "eat") {
            recovery = { hunger: Math.min(100 - currentNeeds.hunger, 14) };
          } else if (next === "drink") {
            recovery = { thirst: Math.min(100 - currentNeeds.thirst, 16) };
          } else if (next === "sleep") {
            recovery = { energy: Math.min(100 - currentNeeds.energy, 14) };
            recoveryDelay = 12_000;
          }
        }
        setAnimationName(next);
        if (next === "walk") {
          const nextPosition = randomPosition();
          setDirection(nextPosition.x < positionRef.current.x ? -1 : 1);
          moveTo(nextPosition);
          actionTimer = window.setTimeout(() => {
            if (!stopped) setAnimationName("idle");
          }, 3_000);
        }
        if (Object.keys(recovery).length > 0) {
          actionTimer = window.setTimeout(() => {
            if (stopped) return;
            setNeeds((current) => ({
              hunger: Math.min(100, current.hunger + (recovery.hunger ?? 0)),
              thirst: Math.min(100, current.thirst + (recovery.thirst ?? 0)),
              energy: Math.min(100, current.energy + (recovery.energy ?? 0)),
              happiness: Math.min(100, current.happiness + (recovery.happiness ?? 0)),
            }));
            setAnimationName("idle");
            scheduleNext();
          }, recoveryDelay);
        } else {
          scheduleNext();
        }
      }, 9_000 + Math.random() * 9_000);
    };

    scheduleNext();
    return () => {
      stopped = true;
      window.clearTimeout(timer);
      window.clearTimeout(actionTimer);
    };
  }, [busy, manifest, reducedMotion, screenSequenceActive, sitting, sleeping]);

  useEffect(() => {
    if (!manifest || reducedMotion || !busy || screenSequenceActive) return;
    const moveWithProgress = () => {
      const nextPosition = progress === null ? randomPosition() : getProgressPosition(progress);
      if (!nextPosition) return;
      setDirection(nextPosition.x < positionRef.current.x ? -1 : 1);
      moveTo(nextPosition);
      setAnimationName(progress === null ? "run" : "walk");
    };
    moveWithProgress();
    const timer = progress === null ? window.setInterval(moveWithProgress, 3_000) : undefined;
    return () => {
      if (timer !== undefined) window.clearInterval(timer);
    };
  }, [busy, progress, manifest, reducedMotion, screenSequenceActive]);

  const animation = manifest?.animations[animationName] ?? manifest?.animations.idle;
  useEffect(() => {
    if (!animation) return;
    if (reducedMotion) {
      setFrame(0);
      return;
    }
    setFrame(0);
    let currentFrame = 0;
    let lastFrameAt = performance.now();
    const frameDuration = 1_000 / (animation.fps * playbackSpeed);
    let requestId = 0;
    const advanceFrame = (now: number) => {
      if (now - lastFrameAt >= frameDuration) {
        const frameCount = Math.floor((now - lastFrameAt) / frameDuration);
        lastFrameAt += frameCount * frameDuration;
        currentFrame = animation.loop
          ? (currentFrame + frameCount) % animation.frames
          : Math.min(animation.frames - 1, currentFrame + frameCount);
        setFrame(currentFrame);
      }
      requestId = window.requestAnimationFrame(advanceFrame);
    };
    requestId = window.requestAnimationFrame(advanceFrame);
    const finish = animation.loop ? undefined : window.setTimeout(() => {
      if (animationName === "screen_leap") {
        setAnimationName("screen_slide");
      } else if (animationName === "screen_slide") {
        setAnimationName("screen_return");
      } else if (animationName === "screen_return") {
        setScreenSequenceActive(false);
        setAnimationName("idle");
      } else {
        setAnimationName("idle");
      }
    }, (animation.frames / (animation.fps * playbackSpeed)) * 1_000);
    return () => {
      window.cancelAnimationFrame(requestId);
      if (finish !== undefined) window.clearTimeout(finish);
    };
  }, [animation, animationName, reducedMotion]);

  useEffect(() => {
    if (!manifest || activeView !== "play" || busy || screenSequenceActive) {
      setSitting(false);
      return;
    }
    function onPointerOver(event: PointerEvent) {
      if (!(event.target instanceof Element) || !event.target.closest(".game-actions .play-button")) return;
      sleepingRef.current = false;
      setSleeping(false);
      setSitting(true);
      const nextPosition = getPlayButtonPosition();
      if (nextPosition) {
        setDirection(1);
        moveTo(nextPosition);
      }
      setAnimationName("sit");
    }
    function onPointerOut(event: PointerEvent) {
      if (!(event.target instanceof Element)) return;
      const button = event.target.closest(".game-actions .play-button");
      if (!button || (event.relatedTarget instanceof Node && button.contains(event.relatedTarget))) return;
      setSitting(false);
    }
    window.addEventListener("pointerover", onPointerOver);
    window.addEventListener("pointerout", onPointerOut);
    return () => {
      window.removeEventListener("pointerover", onPointerOver);
      window.removeEventListener("pointerout", onPointerOut);
    };
  }, [activeView, busy, manifest, screenSequenceActive]);

  useEffect(() => {
    if (!manifest || busy || screenSequenceActive) return;
    function insideSprite(event: MouseEvent): boolean {
      const bounds = spriteRef.current?.getBoundingClientRect();
      return !!bounds
        && event.clientX >= bounds.left
        && event.clientX <= bounds.right
        && event.clientY >= bounds.top
        && event.clientY <= bounds.bottom;
    }
    function isOverControl(event: MouseEvent): boolean {
      return event.target instanceof Element
        && !!event.target.closest("button, a, input, select, textarea, label, [role='button']");
    }
    function onClick(event: MouseEvent) {
      if (!insideSprite(event)) return;
      event.preventDefault();
      event.stopPropagation();
      if (event.detail === 1 && !isOverControl(event)) pet();
    }
    function onDoubleClick(event: MouseEvent) {
      if (!insideSprite(event)) return;
      event.preventDefault();
      event.stopPropagation();
      if (!isOverControl(event)) startScreenSequence();
    }
    window.addEventListener("click", onClick, true);
    window.addEventListener("dblclick", onDoubleClick, true);
    return () => {
      window.removeEventListener("click", onClick, true);
      window.removeEventListener("dblclick", onDoubleClick, true);
    };
  }, [busy, manifest, reducedMotion, screenSequenceActive]);

  if (!manifest || !animation) return null;
  const source = `/pet/${animation.file.replace(/^\/+/, "")}`;
  const label = `Artemis · hambre ${Math.round(needs.hunger)}%, sed ${Math.round(needs.thirst)}%, energía ${Math.round(needs.energy)}%, felicidad ${Math.round(needs.happiness)}%. Clic para acariciar, doble clic para la secuencia de pantalla.`;

  return createPortal(
    <>
      <div className="artemis-lane" aria-hidden="true" />
      <div
        ref={spriteRef}
        className={`artemis-roamer${screenSequenceActive ? " is-screen-sequence" : ""}${sitting ? " is-sitting" : ""}`}
        aria-hidden="true"
        style={{
          height: manifest.frame_height * scale,
          left: screenSequenceActive ? "50%" : `${position.x}px`,
          top: screenSequenceActive ? "50%" : `${position.y}px`,
          transition: reducedMotion
            ? "none"
            : busy && progress !== null
              ? "left 200ms linear, top 200ms ease-in-out"
              : undefined,
          transform: screenSequenceActive ? "translate(-50%, -50%)" : `scaleX(${direction})`,
          width: manifest.frame_width * scale,
        }}
      >
        <span className="artemis-ground-shadow" aria-hidden="true" />
        <img
          alt=""
          aria-hidden="true"
          draggable={false}
          height={manifest.frame_height * scale}
          src={source}
          onError={() => onError(`Artemis: no se pudo cargar el sprite ${animation.file}.`)}
          style={{
            height: manifest.frame_height * scale,
            imageRendering: "pixelated",
            transform: `translateX(-${frame * manifest.frame_width * scale}px)`,
            width: manifest.frame_width * animation.frames * scale,
          }}
          width={manifest.frame_width * animation.frames * scale}
        />
      </div>
      <button
        className="sr-only"
        type="button"
        aria-label={label}
        onClick={pet}
        onDoubleClick={startScreenSequence}
      >
        Acariciar a Artemis
      </button>
    </>,
    document.body,
  );
}
