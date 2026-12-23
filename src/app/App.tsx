import { lazy, Suspense, useEffect, useId, useRef, useState, type ChangeEvent, type CSSProperties, type FormEvent, type MouseEvent as ReactMouseEvent, type ReactNode } from "react";
import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { relaunch } from "@tauri-apps/plugin-process";
import { AnimatePresence, MotionConfig, motion, useReducedMotion } from "framer-motion";
import packageJson from "../../package.json";
import { ArtemisPet } from "./ArtemisPet";
import { SkinHead } from "./SkinHead";
import { SkinModelIcon } from "./SkinModelIcon";
import {
  ArrowUpRight,
  Bell,
  Camera,
  Check,
  Clock3,
  ChevronLeft,
  ChevronRight,
  ChevronDown,
  Command,
  Copy,
  Download,
  ExternalLink,
  FolderOpen,
  Gamepad2,
  Image as ImageIcon,
  LayoutGrid,
  LogOut,
  MoreHorizontal,
  Newspaper,
  PanelLeftClose,
  PanelLeftOpen,
  Package,
  Palette,
  Pencil,
  Plus,
  RefreshCw,
  Search,
  Settings2,
  ShieldCheck,
  Sparkles,
  Terminal,
  Trash2,
  Upload,
  UserRound,
  Volume2,
  VolumeX,
  X,
} from "lucide-react";

type Account = {
  username: string;
  uuid: string;
  skinUrl: string | null;
  skinVariant: "classic" | "slim" | null;
  capeUrls: string[];
  capes: AccountCape[];
};

type AccountCape = {
  id: string;
  url: string;
  state: string;
  alias: string | null;
};

type SavedAccounts = {
  accounts: Account[];
  activeUuid: string | null;
  sessionActive: boolean;
  sessionError: string | null;
};

type SkinLibraryEntry = {
  id: string;
  name: string;
  dataBase64: string;
  width: number;
  height: number;
  active: boolean;
};

type AccountSessionStatus = "checking" | "active" | "signed-out" | "error";

type ActiveView = "play" | "instances" | "explore" | "instance" | "news" | "notifications" | "screenshots" | "profile" | "settings";
type UpdateChannel = "stable" | "beta";

type LauncherRelease = {
  tagName: string;
  name: string;
  body: string;
  publishedAt: string | null;
  url: string;
  prerelease: boolean;
};

type LauncherUpdate = {
  version: string;
  currentVersion: string;
  notes: string | null;
  publishedAt: string | null;
  critical: boolean;
};

type LauncherUpdateProgress = {
  downloaded: number;
  total: number | null;
};

type GameVersion = {
  id: string;
  versionType: string;
  releaseTime: string;
};

type GameInstance = {
  id: string;
  name: string;
  versionId: string;
  ramMb: number;
  jvmArgs: string[];
  createdAt: number;
  gameDirectory: string;
  loader: string | null;
  loaderVersion: string | null;
  loaderProfileId: string | null;
  javaPath: string | null;
  playedSeconds: number;
  coverId: string;
  coverImagePath: string | null;
  coverAccent: string | null;
};

type InstanceLoader = "vanilla" | "fabric" | "forge" | "neoforge" | "quilt";
type LoaderAvailability = Record<
  Exclude<InstanceLoader, "vanilla">,
  { state: "checking" | "available" | "unavailable" | "error"; reason?: string }
>;

type InstanceForm = {
  mode: "create" | "edit" | "clone";
  instanceId?: string;
  name: string;
  versionId: string;
  ramMb: number;
  jvmArgsText: string;
  javaPathText?: string;
  loader?: InstanceLoader;
  loaderVersion?: string;
  coverId: string;
  coverImageBase64?: string;
  coverPreviewUrl?: string;
  coverAccent?: string;
  openCatalogAfterCreate?: boolean;
  catalogProjectType?: CatalogProjectType;
  catalogSource?: "modrinth" | "curseforge";
};

type InstanceModalTab = "new" | "import" | "catalog";
type InstanceCreateRequest = { id: number; tab: InstanceModalTab };
type CatalogProjectType = "mod" | "modpack" | "resourcepack";
type InstanceDetailTarget = "logs" | "loader";

const instanceLoaderChoices: Array<{ id: InstanceLoader; name: string; description: string }> = [
  { id: "vanilla", name: "Vanilla", description: "Minecraft sin modificaciones." },
  { id: "fabric", name: "Fabric", description: "Ligero y con un amplio catálogo de mods." },
  { id: "forge", name: "Forge", description: "Compatible con muchos mods clásicos." },
  { id: "neoforge", name: "NeoForge", description: "Plataforma moderna para modpacks." },
  { id: "quilt", name: "Quilt", description: "Alternativa flexible del ecosistema Fabric." },
];

type InstallProgress = {
  version: string;
  completed: number;
  total: number;
  currentFile: string;
  downloadedBytes: number;
  totalBytes: number;
  speedBytesPerSecond: number;
  etaSeconds: number | null;
};

type GameLog = {
  version: string;
  stream: string;
  line: string;
};

type ModSearchResult = {
  projectId: string;
  title: string;
  description: string;
  iconUrl: string | null;
  downloads: number;
  source: string;
};

type ModVersion = {
  versionId: string;
  version: string;
  publishedAt: string;
};

type InstalledMod = {
  filename: string;
  enabled: boolean;
  iconUrl: string | null;
};

type InstalledResourcePack = {
  filename: string;
};

type LoaderVersion = {
  loader: string;
  version: string;
  stable: boolean;
};

type JavaNewsItem = {
  title: string;
  version: string;
  kind: string;
  date: string;
  summary: string;
  contentPath: string;
};

type ScreenshotInfo = {
  filename: string;
  sizeBytes: number;
  modifiedAt: number;
};

type ScreenshotImage = {
  filename: string;
  mimeType: string;
  dataBase64: string;
};

const clientId = import.meta.env.VITE_MICROSOFT_CLIENT_ID ?? "";
const defaultAccent = "#c4f269";
const accentPresets = ["#c4f269", "#7ee7d8", "#86a8ff", "#d99bff", "#ffad87"];
const instanceCoverOptions = [
  { id: "forest", name: "Bosque" },
  { id: "nether", name: "Nether" },
  { id: "end", name: "End" },
  { id: "desert", name: "Desierto" },
  { id: "ocean", name: "Océano" },
  { id: "snow", name: "Nieve" },
] as const;
const SkinPreview3D = lazy(() => import("./SkinPreview3D").then(({ SkinPreview3D: Component }) => ({ default: Component })));

function instanceCoverUrl(instance: Pick<GameInstance, "coverId" | "coverImagePath">): string | undefined {
  return instance.coverId === "custom" && instance.coverImagePath
    ? convertFileSrc(instance.coverImagePath)
    : undefined;
}

function displayLoaderName(loader: string | null): string {
  if (!loader) return "Vanilla";
  if (loader === "neoforge") return "NeoForge";
  return `${loader.charAt(0).toUpperCase()}${loader.slice(1)}`;
}

type InstanceCoverStyle = CSSProperties & { "--cover-accent"?: string };

function instanceCoverStyle(instance: Pick<GameInstance, "coverId" | "coverImagePath" | "coverAccent">): InstanceCoverStyle | undefined {
  const imageUrl = instanceCoverUrl(instance);
  if (!imageUrl) return undefined;
  return {
    backgroundImage: `linear-gradient(180deg, #07100b45, #080b10d9), url("${imageUrl}")`,
    "--cover-accent": instance.coverAccent ?? undefined,
  };
}

type AppSelectOption = {
  value: string;
  label: string;
  detail?: string;
};

function AppSelect({
  value,
  options,
  onChange,
  ariaLabel,
  disabled = false,
  className = "",
}: {
  value: string;
  options: AppSelectOption[];
  onChange: (value: string) => void;
  ariaLabel: string;
  disabled?: boolean;
  className?: string;
}) {
  const id = useId();
  const rootRef = useRef<HTMLDivElement | null>(null);
  const triggerRef = useRef<HTMLButtonElement | null>(null);
  const [open, setOpen] = useState(false);
  const selected = options.find((option) => option.value === value);

  useEffect(() => {
    if (!open) return;
    function closeOnOutsideClick(event: PointerEvent) {
      if (event.target instanceof Node && !rootRef.current?.contains(event.target)) {
        setOpen(false);
      }
    }
    document.addEventListener("pointerdown", closeOnOutsideClick);
    return () => document.removeEventListener("pointerdown", closeOnOutsideClick);
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const frame = window.requestAnimationFrame(() => {
      rootRef.current?.querySelector<HTMLElement>('[role="option"][aria-selected="true"]')?.focus();
    });
    return () => window.cancelAnimationFrame(frame);
  }, [open]);

  return (
    <div className={`app-select ${className}`.trim()} ref={rootRef}>
      <button
        ref={triggerRef}
        className="app-select-trigger"
        type="button"
        role="combobox"
        aria-label={ariaLabel}
        aria-expanded={open}
        aria-haspopup="listbox"
        aria-controls={id}
        disabled={disabled || options.length === 0}
        onClick={() => setOpen((current) => !current)}
        onKeyDown={(event) => {
          if (!open && (event.key === "ArrowDown" || event.key === "Enter" || event.key === " ")) {
            event.preventDefault();
            setOpen(true);
          }
        }}
      >
        <span className="app-select-value">
          <strong>{selected?.label ?? "Sin opciones"}</strong>
          {selected?.detail && <small>{selected.detail}</small>}
        </span>
        <ChevronDown size={15} aria-hidden="true" />
      </button>
      <AnimatePresence>
        {open && (
          <motion.div
            id={id}
            className="app-select-menu"
            role="listbox"
            aria-label={ariaLabel}
            initial={{ opacity: 0, y: -5, scale: 0.99 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -4, scale: 0.99 }}
            transition={{ duration: 0.14, ease: "easeOut" }}
            onKeyDown={(event) => {
              const items = Array.from(event.currentTarget.querySelectorAll<HTMLElement>('[role="option"]'));
              const currentIndex = items.indexOf(document.activeElement as HTMLElement);
              let nextIndex: number | null = null;
              if (event.key === "ArrowDown") nextIndex = Math.min(items.length - 1, currentIndex + 1);
              if (event.key === "ArrowUp") nextIndex = Math.max(0, currentIndex - 1);
              if (event.key === "Home") nextIndex = 0;
              if (event.key === "End") nextIndex = items.length - 1;
              if (nextIndex !== null) {
                event.preventDefault();
                items[nextIndex]?.focus();
              } else if (event.key === "Escape") {
                event.preventDefault();
                setOpen(false);
                triggerRef.current?.focus();
              }
            }}
          >
            {options.map((option) => (
              <button
                key={option.value}
                type="button"
                className={option.value === value ? "app-select-option selected" : "app-select-option"}
                role="option"
                aria-selected={option.value === value}
                onClick={() => {
                  onChange(option.value);
                  setOpen(false);
                  triggerRef.current?.focus();
                }}
              >
                <span><strong>{option.label}</strong>{option.detail && <small>{option.detail}</small>}</span>
                {option.value === value && <Check size={14} aria-hidden="true" />}
              </button>
            ))}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

function CapeTexturePreview({ url, name }: { url: string; name: string }) {
  const [status, setStatus] = useState<"loading" | "ready" | "error">("loading");

  useEffect(() => {
    let mounted = true;
    setStatus("loading");
    const image = new Image();
    image.onload = () => {
      if (!mounted) return;
      setStatus(image.naturalWidth >= 64 && image.naturalHeight >= 32 ? "ready" : "error");
    };
    image.onerror = () => {
      if (mounted) setStatus("error");
    };
    image.src = url;
    return () => {
      mounted = false;
      image.onload = null;
      image.onerror = null;
    };
  }, [url]);

  return (
    <span
      className={`profile-cape-texture-preview ${status}`}
      style={{ backgroundImage: `url("${url}")` }}
      role="img"
      aria-label={status === "ready" ? `Capa ${name}` : status === "loading" ? `Cargando capa ${name}` : `Vista previa no disponible: ${name}`}
    >
      {status === "loading" && <span className="profile-cape-art-fallback" aria-hidden="true"><span className="spinner" /></span>}
      {status === "error" && <span className="profile-cape-art-fallback"><Sparkles size={20} /></span>}
    </span>
  );
}

function playNotificationChime() {
  let context: AudioContext;
  try {
    context = new window.AudioContext();
  } catch (reason) {
    console.warn("No se pudo iniciar el sonido de notificación.", reason);
    return;
  }

  const play = () => {
    const start = context.currentTime;
    [
      { frequency: 880, offset: 0, duration: 0.12 },
      { frequency: 1174.66, offset: 0.1, duration: 0.2 },
    ].forEach(({ frequency, offset, duration }) => {
      const oscillator = context.createOscillator();
      const gain = context.createGain();
      const noteStart = start + offset;
      oscillator.type = "sine";
      oscillator.frequency.setValueAtTime(frequency, noteStart);
      gain.gain.setValueAtTime(0.0001, noteStart);
      gain.gain.exponentialRampToValueAtTime(0.045, noteStart + 0.015);
      gain.gain.exponentialRampToValueAtTime(0.0001, noteStart + duration);
      oscillator.connect(gain);
      gain.connect(context.destination);
      oscillator.start(noteStart);
      oscillator.stop(noteStart + duration + 0.02);
    });
    window.setTimeout(() => {
      void context.close().catch((reason: unknown) => {
        console.warn("No se pudo cerrar el sonido de notificación.", reason);
      });
    }, 500);
  };

  if (context.state === "suspended") {
    void context.resume().then(play).catch((reason: unknown) => {
      console.warn("El navegador bloqueó el sonido de notificación.", reason);
      void context.close().catch(() => undefined);
    });
  } else {
    play();
  }
}

function App() {
  const prefersReducedMotion = useReducedMotion();

  useEffect(() => {
    const preventNativeContextMenu = (event: MouseEvent) => event.preventDefault();
    window.addEventListener("contextmenu", preventNativeContextMenu);
    return () => window.removeEventListener("contextmenu", preventNativeContextMenu);
  }, []);
  const [account, setAccount] = useState<Account | null>(null);
  const [savedAccounts, setSavedAccounts] = useState<Account[]>([]);
  const [sessionStatus, setSessionStatus] = useState<AccountSessionStatus>("checking");
  const [authError, setAuthError] = useState<string | null>(null);
  const [switchingAccountId, setSwitchingAccountId] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [signingIn, setSigningIn] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [versions, setVersions] = useState<GameVersion[]>([]);
  const [versionsError, setVersionsError] = useState<string | null>(null);
  const [selectedVersion, setSelectedVersion] = useState("");
  const [versionsLoading, setVersionsLoading] = useState(true);
  const [instances, setInstances] = useState<GameInstance[]>([]);
  const [instancesLoading, setInstancesLoading] = useState(true);
  const [selectedInstanceId, setSelectedInstanceId] = useState(() =>
    window.localStorage.getItem("aether.last-instance") ?? "",
  );
  const [activeModsCount, setActiveModsCount] = useState<number | null>(null);
  const [catalogTarget, setCatalogTarget] = useState<{
    instanceId: string;
    loader: InstanceLoader;
    projectType: CatalogProjectType;
    source: "modrinth" | "curseforge";
  } | null>(null);
  const [instanceCreateRequest, setInstanceCreateRequest] = useState<InstanceCreateRequest | null>(null);
  const instanceCreateSequenceRef = useRef(0);
  const [instanceDetailRequest, setInstanceDetailRequest] = useState<{
    id: number;
    instanceId: string;
    target: InstanceDetailTarget;
  } | null>(null);
  const instanceDetailSequenceRef = useRef(0);
  const [activeView, setActiveView] = useState<ActiveView>("play");
  const [updateChannel, setUpdateChannel] = useState<UpdateChannel>(() =>
    window.localStorage.getItem("aether.update-channel") === "beta" ? "beta" : "stable",
  );
  const [notificationSoundEnabled, setNotificationSoundEnabled] = useState(() =>
    window.localStorage.getItem("aether.notification-sound") !== "false",
  );
  const [launcherReleases, setLauncherReleases] = useState<LauncherRelease[]>([]);
  const [launcherUpdate, setLauncherUpdate] = useState<LauncherUpdate | null>(null);
  const [updateChecking, setUpdateChecking] = useState(true);
  const [updateInstalling, setUpdateInstalling] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<LauncherUpdateProgress | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);
  const [readNotificationIds, setReadNotificationIds] = useState<string[]>(() => {
    try {
      const saved = JSON.parse(window.localStorage.getItem("aether.read-notifications") ?? "[]");
      return Array.isArray(saved) ? saved.filter((value): value is string => typeof value === "string") : [];
    } catch {
      return [];
    }
  });
  const launcherUpdateRequestRef = useRef(0);
  const knownReleaseTagsRef = useRef<{ channel: UpdateChannel; tags: Set<string> } | null>(null);
  const notificationSoundEnabledRef = useRef(notificationSoundEnabled);
  const [navigationIndex, setNavigationIndex] = useState(0);
  const navigationHistoryRef = useRef<ActiveView[]>(["play"]);
  const [instancePickerOpen, setInstancePickerOpen] = useState(false);
  const instancePickerRef = useRef<HTMLDivElement | null>(null);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(() => {
    const saved = window.localStorage.getItem("aether.sidebar-collapsed");
    return saved === null ? window.matchMedia("(max-width: 820px)").matches : saved === "true";
  });
  const [accentColor, setAccentColor] = useState(() => {
    const saved = window.localStorage.getItem("aether.accent");
    return saved && /^#[\da-f]{6}$/i.test(saved) ? saved : defaultAccent;
  });
  const [mascotEnabled, setMascotEnabled] = useState(() =>
    window.localStorage.getItem("aether.mascot-enabled") !== "false",
  );
  const [savingInstance, setSavingInstance] = useState(false);
  const [installed, setInstalled] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [progress, setProgress] = useState<InstallProgress | null>(null);
  const [launching, setLaunching] = useState(false);
  const [running, setRunning] = useState(false);
  const [startingInstanceId, setStartingInstanceId] = useState<string | null>(null);
  const [logs, setLogs] = useState<string[]>([]);
  const [logsInstanceId, setLogsInstanceId] = useState<string | null>(null);
  const [skinUploading, setSkinUploading] = useState(false);
  const [skinError, setSkinError] = useState<string | null>(null);
  const activeInstance = instances.find((instance) => instance.id === selectedInstanceId) ?? null;
  const unreadNotifications = launcherReleases.filter(
    (release) => !readNotificationIds.includes(`release:${release.tagName}`),
  ).length + (launcherUpdate && !readNotificationIds.includes(`update:${launcherUpdate.version}`) ? 1 : 0);

  function navigateToView(nextView: ActiveView) {
    if (nextView === activeView) return;
    const history = navigationHistoryRef.current.slice(0, navigationIndex + 1);
    history.push(nextView);
    navigationHistoryRef.current = history;
    setNavigationIndex(history.length - 1);
    setActiveView(nextView);
  }

  function requestInstanceCreation(tab: InstanceModalTab) {
    instanceCreateSequenceRef.current += 1;
    setInstanceCreateRequest({ id: instanceCreateSequenceRef.current, tab });
    navigateToView("instances");
  }

  function openInstanceDetails(target: InstanceDetailTarget, instanceId: string) {
    const instance = instances.find((entry) => entry.id === instanceId);
    if (!instance) return;
    setSelectedInstanceId(instance.id);
    setSelectedVersion(instance.versionId);
    instanceDetailSequenceRef.current += 1;
    setInstanceDetailRequest({
      id: instanceDetailSequenceRef.current,
      instanceId: instance.id,
      target,
    });
    navigateToView("instance");
  }

  function clearInstanceCreateRequest(id: number) {
    setInstanceCreateRequest((current) => current?.id === id ? null : current);
  }

  function moveViewHistory(direction: -1 | 1) {
    const nextIndex = navigationIndex + direction;
    const nextView = navigationHistoryRef.current[nextIndex];
    if (!nextView) return;
    setNavigationIndex(nextIndex);
    setActiveView(nextView);
  }

  async function refreshLauncherUpdates(channel: UpdateChannel, background = false) {
    const requestId = ++launcherUpdateRequestRef.current;
    if (!background) setUpdateChecking(true);
    setUpdateError(null);
    const [releasesResult, updateResult] = await Promise.allSettled([
      invoke<LauncherRelease[]>("list_launcher_releases", { channel }),
      invoke<LauncherUpdate | null>("check_launcher_update", { channel }),
    ]);
    if (requestId !== launcherUpdateRequestRef.current) return;

    const errors: string[] = [];
    if (releasesResult.status === "fulfilled") {
      const releases = releasesResult.value;
      const known = knownReleaseTagsRef.current;
      if (known?.channel === channel) {
        const newReleaseDetected = releases.some((release) => !known.tags.has(release.tagName));
        if (newReleaseDetected && notificationSoundEnabledRef.current) playNotificationChime();
        releases.forEach((release) => known.tags.add(release.tagName));
      } else {
        knownReleaseTagsRef.current = {
          channel,
          tags: new Set(releases.map((release) => release.tagName)),
        };
      }
      setLauncherReleases(releases);
    } else errors.push(`Historial: ${errorMessage(releasesResult.reason)}`);
    if (updateResult.status === "fulfilled") setLauncherUpdate(updateResult.value);
    else {
      setLauncherUpdate(null);
      errors.push(`Actualización: ${errorMessage(updateResult.reason)}`);
    }
    setUpdateError(errors.length ? errors.join(" ") : null);
    if (!background) setUpdateChecking(false);
  }

  async function installLauncherUpdate() {
    if (!launcherUpdate || updateInstalling) return;
    setUpdateInstalling(true);
    setUpdateError(null);
    setUpdateProgress({ downloaded: 0, total: null });
    try {
      await invoke("install_launcher_update", {
        channel: updateChannel,
        version: launcherUpdate.version,
      });
    } catch (reason) {
      setUpdateError(errorMessage(reason));
      setUpdateInstalling(false);
      setUpdateProgress(null);
    }
  }

  function markNotificationsAsRead() {
    const ids = [
      ...launcherReleases.map((release) => `release:${release.tagName}`),
      ...(launcherUpdate ? [`update:${launcherUpdate.version}`] : []),
    ];
    const updated = [...new Set([...readNotificationIds, ...ids])];
    if (updated.length === readNotificationIds.length) return;
    setReadNotificationIds(updated);
    window.localStorage.setItem("aether.read-notifications", JSON.stringify(updated));
  }

  useEffect(() => {
    window.localStorage.setItem("aether.update-channel", updateChannel);
    void refreshLauncherUpdates(updateChannel);
    const pollId = window.setInterval(() => {
      void refreshLauncherUpdates(updateChannel, true);
    }, 2 * 60 * 1000);
    return () => window.clearInterval(pollId);
  }, [updateChannel]);

  useEffect(() => {
    notificationSoundEnabledRef.current = notificationSoundEnabled;
    window.localStorage.setItem("aether.notification-sound", String(notificationSoundEnabled));
  }, [notificationSoundEnabled]);

  useEffect(() => {
    if (activeView === "notifications") markNotificationsAsRead();
  }, [activeView, launcherReleases, launcherUpdate?.version]);

  useEffect(() => {
    let active = true;
    let unlistenProgress: (() => void) | undefined;
    let unlistenInstalled: (() => void) | undefined;
    listen<LauncherUpdateProgress>("launcher-update-progress", (event) => {
      if (active) setUpdateProgress(event.payload);
    }).then((unlisten) => {
      if (active) unlistenProgress = unlisten;
      else unlisten();
    }).catch((reason: unknown) => {
      if (active) setUpdateError(errorMessage(reason));
    });
    listen("launcher-update-installed", () => {
      void relaunch().catch((reason: unknown) => {
        setUpdateError(`La actualización se instaló, pero no se pudo reiniciar el launcher: ${errorMessage(reason)}`);
        setUpdateInstalling(false);
      });
    }).then((unlisten) => {
      if (active) unlistenInstalled = unlisten;
      else unlisten();
    }).catch((reason: unknown) => {
      if (active) setUpdateError(errorMessage(reason));
    });
    return () => {
      active = false;
      unlistenProgress?.();
      unlistenInstalled?.();
    };
  }, []);

  useEffect(() => {
    if (!instancePickerOpen) return;
    function onPointerDown(event: PointerEvent) {
      if (event.target instanceof Node && !instancePickerRef.current?.contains(event.target)) {
        setInstancePickerOpen(false);
      }
    }
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape") setInstancePickerOpen(false);
    }
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [instancePickerOpen]);

  useEffect(() => {
    if (instances.some((instance) => instance.id === selectedInstanceId)) {
      window.localStorage.setItem("aether.last-instance", selectedInstanceId);
    }
  }, [instances, selectedInstanceId]);

  useEffect(() => {
    if (!activeInstance) {
      setActiveModsCount(null);
      return;
    }
    let active = true;
    setActiveModsCount(null);
    invoke<InstalledMod[]>("list_installed_mods", { instanceId: activeInstance.id })
      .then((mods) => {
        if (active) setActiveModsCount(mods.length);
      })
      .catch((reason: unknown) => {
        if (active) setError(`No se pudieron cargar los mods de ${activeInstance.name}: ${errorMessage(reason)}`);
      });
    return () => {
      active = false;
    };
  }, [activeInstance?.id]);

  useEffect(() => {
    document.documentElement.style.setProperty("--accent", accentColor);
    window.localStorage.setItem("aether.accent", accentColor);
  }, [accentColor]);

  useEffect(() => {
    window.localStorage.setItem("aether.sidebar-collapsed", String(sidebarCollapsed));
  }, [sidebarCollapsed]);

  useEffect(() => {
    window.localStorage.setItem("aether.mascot-enabled", String(mascotEnabled));
  }, [mascotEnabled]);

  useEffect(() => {
    const names: Record<ActiveView, string> = {
      play: "Jugar",
      instances: "Instancias",
      explore: "Explorar",
      instance: activeInstance?.name ?? "Instancia",
      news: "Noticias",
      notifications: "Notificaciones",
      screenshots: "Capturas",
      profile: "Perfil",
      settings: "Preferencias",
    };
    document.title = `${names[activeView]} · Aether Launcher`;
  }, [activeInstance?.name, activeView]);

  useEffect(() => {
    let mounted = true;
    invoke<SavedAccounts>("get_saved_accounts", { clientId })
      .then((saved) => {
        if (!mounted) return;
        const activeAccount = saved.activeUuid
          ? saved.accounts.find((savedAccount) => savedAccount.uuid === saved.activeUuid) ?? null
          : null;
        setSavedAccounts(saved.accounts);
        setAccount(activeAccount);
        setSessionStatus(saved.sessionActive ? "active" : saved.activeUuid ? "error" : "signed-out");
        setAuthError(saved.sessionError);
      })
      .catch((reason: unknown) => {
        if (mounted) {
          setAuthError(errorMessage(reason));
          setSessionStatus("error");
          setError(errorMessage(reason));
        }
      })
      .finally(() => {
        if (mounted) setLoading(false);
      });
    invoke<GameVersion[]>("list_game_versions")
      .then((available) => {
        if (!mounted) return;
        setVersions(available);
        setVersionsError(null);
      })
      .catch((reason: unknown) => {
        if (mounted) setVersionsError(errorMessage(reason));
      })
      .finally(() => {
        if (mounted) setVersionsLoading(false);
      });
    invoke<GameInstance[]>("list_instances")
      .then((savedInstances) => {
        if (!mounted) return;
        setInstances(savedInstances);
        const preferredInstance = savedInstances.find(
          (instance) => instance.id === window.localStorage.getItem("aether.last-instance"),
        ) ?? savedInstances[0];
        if (preferredInstance) {
          setSelectedInstanceId(preferredInstance.id);
          setSelectedVersion(preferredInstance.versionId);
        }
      })
      .catch((reason: unknown) => {
        if (mounted) setError(errorMessage(reason));
      })
      .finally(() => {
        if (mounted) setInstancesLoading(false);
      });

    let unlistenProgress: (() => void) | undefined;
    let unlistenLog: (() => void) | undefined;
    let unlistenExit: (() => void) | undefined;
    listen<InstallProgress>("install-progress", (event) => {
      if (mounted) setProgress(event.payload);
    }).then((unlisten) => {
      if (mounted) unlistenProgress = unlisten;
      else unlisten();
    }).catch((reason: unknown) => {
      if (mounted) setError(errorMessage(reason));
    });
    listen<GameLog>("minecraft-log", (event) => {
      if (mounted) {
        setLogs((current) => [...current.slice(-119), event.payload.line]);
      }
    }).then((unlisten) => {
      if (mounted) unlistenLog = unlisten;
      else unlisten();
    }).catch((reason: unknown) => {
      if (mounted) setError(errorMessage(reason));
    });
    listen<{
      version: string;
      success?: boolean;
      code?: number | null;
      error?: string;
      instanceId?: string;
      playedSeconds?: number;
      playTimeError?: string;
    }>(
      "minecraft-exit",
      (event) => {
        if (!mounted) return;
        setRunning(false);
        const { success, code, error: processError, instanceId, playedSeconds, playTimeError } = event.payload;
        if (instanceId && playedSeconds !== undefined) {
          setInstances((current) => current.map((instance) =>
            instance.id === instanceId ? { ...instance, playedSeconds } : instance,
          ));
        }
        setError(
          processError ??
            playTimeError ??
            (success ? null : `Minecraft se cerró con el código ${code ?? "desconocido"}.`),
        );
      },
    ).then((unlisten) => {
      if (mounted) unlistenExit = unlisten;
      else unlisten();
    }).catch((reason: unknown) => {
      if (mounted) setError(errorMessage(reason));
    });
    return () => {
      mounted = false;
      unlistenProgress?.();
      unlistenLog?.();
      unlistenExit?.();
    };
  }, []);

  useEffect(() => {
    let mounted = true;
    if (!selectedInstanceId || !selectedVersion) {
      setInstalled(false);
      return () => {
        mounted = false;
      };
    }
    setInstalled(false);
    invoke<boolean>("is_instance_installed", { instanceId: selectedInstanceId })
      .then((value) => {
        if (mounted) setInstalled(value);
      })
      .catch((reason: unknown) => {
        if (mounted) setError(errorMessage(reason));
      });
    return () => {
      mounted = false;
    };
  }, [selectedInstanceId, selectedVersion, instances]);

  useEffect(() => {
    function onKeyDown(event: KeyboardEvent) {
      if (!event.metaKey && !event.ctrlKey) return;
      const target = event.target;
      if (
        target instanceof HTMLElement
        && (target.isContentEditable || target.closest("input, textarea, select"))
      ) return;
      const viewByKey: Record<string, typeof activeView> = {
        "1": "play",
        "2": "instances",
        "3": "explore",
        "4": "news",
        "5": "settings",
        ",": "settings",
      };
      const nextView = viewByKey[event.key.toLowerCase()];
      if (nextView) {
        event.preventDefault();
        navigateToView(nextView);
        return;
      }
      if (target instanceof HTMLElement && target.closest("button")) return;
      if (activeView !== "play" || event.key !== "Enter") return;
      event.preventDefault();
      if (installed) void launchGame();
      else if (!installing && selectedInstanceId) void installGame();
    }
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [activeView, installed, installing, launching, navigateToView, running, selectedInstanceId]);

  async function signIn() {
    setSigningIn(true);
    setError(null);
    setAuthError(null);
    try {
      const signedIn = await invoke<Account>("login_with_microsoft", { clientId });
      setAccount(signedIn);
      setSavedAccounts((current) => [
        signedIn,
        ...current.filter((savedAccount) => savedAccount.uuid !== signedIn.uuid),
      ]);
      setSessionStatus("active");
    } catch (reason) {
      const message = errorMessage(reason);
      setAuthError(message);
      setError(message);
    } finally {
      setSigningIn(false);
    }
  }

  async function signOut() {
    setError(null);
    setAuthError(null);
    try {
      await invoke("logout");
      setAccount(null);
      setSessionStatus("signed-out");
      const saved = await invoke<SavedAccounts>("get_saved_accounts", { clientId });
      setSavedAccounts(saved.accounts);
      setAuthError(saved.sessionError);
    } catch (reason) {
      const message = errorMessage(reason);
      setAuthError(message);
      setError(message);
    }
  }

  async function switchAccount(uuid: string) {
    setSwitchingAccountId(uuid);
    setAuthError(null);
    try {
      const switched = await invoke<Account>("switch_microsoft_account", {
        clientId,
        accountUuid: uuid,
      });
      setAccount(switched);
      setSavedAccounts((current) => [
        switched,
        ...current.filter((savedAccount) => savedAccount.uuid !== switched.uuid),
      ]);
      setSessionStatus("active");
    } catch (reason) {
      const message = errorMessage(reason);
      setAuthError(message);
      setError(message);
    } finally {
      setSwitchingAccountId(null);
    }
  }

  async function reloadSavedAccounts() {
    setAuthError(null);
    try {
      const saved = await invoke<SavedAccounts>("get_saved_accounts", { clientId });
      const activeAccount = saved.activeUuid
        ? saved.accounts.find((savedAccount) => savedAccount.uuid === saved.activeUuid) ?? null
        : null;
      setSavedAccounts(saved.accounts);
      setAccount(activeAccount);
      setSessionStatus(saved.sessionActive ? "active" : saved.activeUuid ? "error" : "signed-out");
      setAuthError(saved.sessionError);
    } catch (reason) {
      const message = errorMessage(reason);
      setAuthError(message);
      setSessionStatus("error");
      setError(message);
    }
  }

  async function applyLibrarySkin(
    skin: SkinLibraryEntry,
    variant: "classic" | "slim",
  ): Promise<Account | null> {
    if (!account) {
      setSkinError("Conecta una cuenta Microsoft antes de aplicar una skin.");
      return null;
    }
    setSkinUploading(true);
    setSkinError(null);
    try {
      const updated = await invoke<Account>("upload_skin", {
        clientId,
        skinBase64: skin.dataBase64,
        variant,
      });
      setAccount(updated);
      setSavedAccounts((current) => current.map((savedAccount) =>
        savedAccount.uuid === updated.uuid ? updated : savedAccount,
      ));
      if (updated.skinUrl) {
        try {
          await invoke("mark_skin_active", {
            skinId: skin.id,
            textureUrl: updated.skinUrl,
          });
        } catch (reason) {
          setSkinError(`La skin se aplicó, pero no se pudo actualizar su marca en la biblioteca: ${errorMessage(reason)}`);
        }
      }
      return updated;
    } catch (reason) {
      setSkinError(errorMessage(reason));
      return null;
    } finally {
      setSkinUploading(false);
    }
  }

  async function applyCurrentSkinModel(variant: "classic" | "slim"): Promise<Account | null> {
    if (!account) return null;
    setSkinUploading(true);
    setSkinError(null);
    try {
      const updated = await invoke<Account>("set_skin_model", { clientId, variant });
      setAccount(updated);
      setSavedAccounts((current) => current.map((savedAccount) =>
        savedAccount.uuid === updated.uuid ? updated : savedAccount,
      ));
      return updated;
    } catch (reason) {
      setSkinError(errorMessage(reason));
      return null;
    } finally {
      setSkinUploading(false);
    }
  }

  async function refreshMinecraftProfile() {
    setAuthError(null);
    try {
      const updated = await invoke<Account>("refresh_minecraft_profile", { clientId });
      setAccount(updated);
      setSavedAccounts((current) => current.map((savedAccount) =>
        savedAccount.uuid === updated.uuid ? updated : savedAccount,
      ));
      setSessionStatus("active");
      return updated;
    } catch (reason) {
      setAuthError(errorMessage(reason));
      setSessionStatus("error");
      throw reason;
    }
  }

  async function updateActiveCape(capeId: string | null) {
    setAuthError(null);
    try {
      const updated = await invoke<Account>("set_active_cape", { clientId, capeId });
      setAccount(updated);
      setSavedAccounts((current) => current.map((savedAccount) =>
        savedAccount.uuid === updated.uuid ? updated : savedAccount,
      ));
      setSessionStatus("active");
      return updated;
    } catch (reason) {
      setAuthError(errorMessage(reason));
      throw reason;
    }
  }

  async function reloadVersions() {
    setVersionsLoading(true);
    setVersionsError(null);
    try {
      setVersions(await invoke<GameVersion[]>("list_game_versions"));
    } catch (reason) {
      setVersionsError(errorMessage(reason));
    } finally {
      setVersionsLoading(false);
    }
  }

  async function installGame(instanceId = selectedInstanceId) {
    if (!instanceId || installing) return;
    setInstalling(true);
    setProgress(null);
    setError(null);
    try {
      await invoke("install_instance", { instanceId });
      setInstalled(true);
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setInstalling(false);
    }
  }

  async function launchGame(instanceId = selectedInstanceId) {
    if (updateChecking) {
      setError("Espera mientras se comprueba si hay actualizaciones críticas.");
      return;
    }
    if (launcherUpdate?.critical) {
      setError("Hay una actualización crítica pendiente. Instálala antes de iniciar Minecraft.");
      navigateToView("notifications");
      return;
    }
    if (!instanceId || !account || launching || running) return;
    setLaunching(true);
    setRunning(true);
    setError(null);
    setLogs([]);
    setLogsInstanceId(instanceId);
    try {
      await invoke("launch_instance", { instanceId, clientId });
      setRunning(true);
      try {
        window.localStorage.setItem(`aether.last-session.${instanceId}`, String(Date.now()));
      } catch (reason) {
        setError(`Minecraft se inició, pero no se pudo guardar la fecha de la última sesión: ${errorMessage(reason)}`);
      }
    } catch (reason) {
      setRunning(false);
      setError(errorMessage(reason));
    } finally {
      setLaunching(false);
    }
  }

  async function saveInstance(form: InstanceForm) {
    setSavingInstance(true);
    setError(null);
    try {
      const shouldOpenCatalog = form.mode === "create" && form.openCatalogAfterCreate;
      if (
        form.mode === "create"
        && form.loader
        && form.loader !== "vanilla"
        && (!shouldOpenCatalog || form.catalogProjectType === "mod")
        && !form.loaderVersion
      ) {
        throw new Error(`No hay una versión compatible de ${form.loader} para Minecraft ${form.versionId}.`);
      }
      const payload = {
        name: form.name.trim(),
        versionId: form.versionId,
        ramMb: Number(form.ramMb),
        jvmArgs: form.jvmArgsText.split(/\r?\n/).map((value) => value.trim()).filter(Boolean),
        coverId: form.coverId,
        coverImageBase64: form.coverImageBase64 ?? null,
        coverAccent: form.coverAccent ?? null,
      };
      const command = form.mode === "create"
        ? "create_instance"
        : form.mode === "clone"
          ? "clone_instance"
          : "update_instance";
      let instance = await invoke<GameInstance>(command, {
        ...payload,
        ...(form.instanceId ? { instanceId: form.instanceId } : {}),
      });
      if (form.javaPathText !== undefined) {
        try {
          instance = await invoke<GameInstance>("set_instance_java_path", {
            instanceId: instance.id,
            javaPath: form.javaPathText.trim() || null,
          });
        } catch (reason) {
          const savedDescription = form.mode === "edit" ? "La instancia se guardó" : form.mode === "clone" ? "La copia se creó" : "La instancia se creó";
          setError(`${savedDescription}, pero no se pudo guardar la ruta de Java: ${errorMessage(reason)}`);
        }
      }
      setInstances((current) => {
        const exists = current.some((item) => item.id === instance.id);
        return exists
          ? current.map((item) => item.id === instance.id ? instance : item)
          : [...current, instance];
      });
      setSelectedInstanceId(instance.id);
      setSelectedVersion(instance.versionId);
      if (form.mode !== "edit") navigateToView("instance");
      let loaderInstalled = true;
      if (
        form.mode === "create"
        && form.loader
        && form.loader !== "vanilla"
        && form.loaderVersion
        && (!shouldOpenCatalog || form.catalogProjectType === "mod")
      ) {
        setInstalling(true);
        setProgress(null);
        try {
          instance = await invoke<GameInstance>("install_loader", {
            instanceId: instance.id,
            loader: form.loader,
            loaderVersion: form.loaderVersion,
          });
          setInstances((current) => current.map((item) => item.id === instance.id ? instance : item));
        } catch (reason) {
          loaderInstalled = false;
          setError(`La instancia se creó, pero no se pudo instalar ${form.loader}: ${errorMessage(reason)}`);
        } finally {
          setInstalling(false);
        }
      }
      if (shouldOpenCatalog && form.loader && form.loader !== "vanilla" && loaderInstalled) {
        setCatalogTarget({
          instanceId: instance.id,
          loader: form.loader,
          projectType: form.catalogProjectType ?? "modpack",
          source: form.catalogSource ?? "modrinth",
        });
      }
      return instance;
    } catch (reason) {
      setError(errorMessage(reason));
      throw reason;
    } finally {
      setSavingInstance(false);
    }
  }

  async function removeInstance(instance: GameInstance) {
    setError(null);
    try {
      await invoke("delete_instance", { instanceId: instance.id });
      const remaining = instances.filter((item) => item.id !== instance.id);
      setInstances(remaining);
      if (selectedInstanceId === instance.id) {
        const next = remaining[0];
        setSelectedInstanceId(next?.id ?? "");
        setSelectedVersion(next?.versionId ?? "");
      }
    } catch (reason) {
      setError(errorMessage(reason));
      throw reason;
    }
  }

  async function openInstanceFolder(instanceId: string) {
    setError(null);
    try {
      await invoke("open_instance_folder", { instanceId });
    } catch (reason) {
      setError(errorMessage(reason));
    }
  }

  async function playInstance(instance: GameInstance) {
    if (!account || launching || running || installing || startingInstanceId) return;
    setSelectedInstanceId(instance.id);
    setSelectedVersion(instance.versionId);
    navigateToView("play");
    setStartingInstanceId(instance.id);
    try {
      const isInstalled = await invoke<boolean>("is_instance_installed", { instanceId: instance.id });
      if (isInstalled) await launchGame(instance.id);
      else await installGame(instance.id);
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setStartingInstanceId(null);
    }
  }

  return (
    <MotionConfig reducedMotion="user">
    <main className={`app-shell${sidebarCollapsed ? " sidebar-is-collapsed" : ""}${mascotEnabled ? " has-mascot" : ""}`}>
      <div className="ambient ambient-one" />
      <div className="ambient ambient-two" />
      <aside className={sidebarCollapsed ? "sidebar is-collapsed" : "sidebar"} id="main-sidebar">
        <div className="sidebar-header">
        <a className="brand" href="#" aria-label="Aether, inicio">
          <div className="brand-mark"><Sparkles size={19} strokeWidth={2.2} /></div>
          <span>AETHER<span className="brand-period">.</span></span>
        </a>
        <button
          className="sidebar-toggle"
          type="button"
          onClick={() => setSidebarCollapsed((collapsed) => !collapsed)}
          aria-label={sidebarCollapsed ? "Expandir barra lateral" : "Contraer barra lateral"}
          aria-controls="main-sidebar"
          aria-expanded={!sidebarCollapsed}
          title={sidebarCollapsed ? "Expandir barra lateral" : "Contraer barra lateral"}
        >
          {sidebarCollapsed
            ? <PanelLeftOpen size={18} strokeWidth={1.8} />
            : <PanelLeftClose size={18} strokeWidth={1.8} />}
        </button>
        </div>

        <div className="nav-label">LANZADOR</div>
        <nav className="primary-nav" aria-label="Navegación principal">
          <button
            className={activeView === "play" ? "nav-item active" : "nav-item"}
            type="button"
            onClick={() => navigateToView("play")}
            aria-label="Ir a jugar"
            title="Jugar"
            aria-current={activeView === "play" ? "page" : undefined}
          >
            <Gamepad2 size={18} /><span>Jugar</span>
          </button>
          <button
            className={activeView === "instances" || activeView === "instance" ? "nav-item active" : "nav-item"}
            type="button"
            onClick={() => navigateToView("instances")}
            disabled={installing}
            aria-label="Ir a instancias"
            title="Instancias"
            aria-current={activeView === "instances" || activeView === "instance" ? "page" : undefined}
          >
            <LayoutGrid size={18} /><span>Instancias</span>
          </button>
          <button
            className={activeView === "explore" ? "nav-item active" : "nav-item"}
            type="button"
            onClick={() => navigateToView("explore")}
            aria-label="Ir a explorar"
            title="Explorar"
            aria-current={activeView === "explore" ? "page" : undefined}
          >
            <Search size={18} /><span>Explorar</span>
          </button>
          <button
            className={activeView === "news" ? "nav-item active" : "nav-item"}
            type="button"
            onClick={() => navigateToView("news")}
            aria-label="Ir a noticias"
            title="Noticias"
            aria-current={activeView === "news" ? "page" : undefined}
          >
            <Newspaper size={18} /><span>Noticias</span>
          </button>
          <button
            className={activeView === "settings" ? "nav-item active" : "nav-item"}
            type="button"
            onClick={() => navigateToView("settings")}
            aria-label="Ir a preferencias"
            title="Preferencias"
            aria-current={activeView === "settings" ? "page" : undefined}
          >
            <Settings2 size={18} /><span>Preferencias</span>
          </button>
        </nav>

        <div className="sidebar-bottom">
          <div className="sidebar-divider" />
          <button
            className={activeView === "notifications" ? "sidebar-notifications active" : "sidebar-notifications"}
            type="button"
            onClick={() => navigateToView("notifications")}
            aria-label={unreadNotifications > 0 ? `Notificaciones, ${unreadNotifications} sin leer` : "Abrir notificaciones"}
            title="Notificaciones"
            aria-current={activeView === "notifications" ? "page" : undefined}
          >
            <Bell size={17} aria-hidden="true" />
            <span>Notificaciones</span>
            {unreadNotifications > 0 && <small>{unreadNotifications > 9 ? "9+" : unreadNotifications}</small>}
          </button>
          <button
            className={activeView === "profile" ? "sidebar-account active" : "sidebar-account"}
            type="button"
            onClick={() => navigateToView("profile")}
            aria-label={account ? `Abrir perfil de ${account.username}` : "Abrir perfil e iniciar sesión"}
            title={account?.username ?? "Mi perfil"}
            aria-current={activeView === "profile" ? "page" : undefined}
          >
            <span className="sidebar-account-avatar">
              {account
                ? <SkinHead skinUrl={account.skinUrl} alt="" />
                : <UserRound size={17} aria-hidden="true" />}
            </span>
            <span className="sidebar-account-copy">
              <strong>{account?.username ?? "Mi perfil"}</strong>
              <small>{account ? "Cuenta Minecraft" : "Iniciar sesión"}</small>
            </span>
          </button>
          <div className="sidebar-version">
            <span className="status-dot" /> AETHER EARLY ACCESS <span>{packageJson.version}</span>
          </div>
        </div>
      </aside>

      <section className="main-panel">
        <header className="topbar">
          <div className="topbar-leading">
            <div className="navigation-history" aria-label="Historial de navegación">
              <button
                className="icon-button navigation-history-button"
                type="button"
                onClick={() => moveViewHistory(-1)}
                disabled={navigationIndex === 0}
                aria-label="Ir a la página anterior"
                title="Atrás"
              >
                <ChevronLeft size={18} />
              </button>
              <button
                className="icon-button navigation-history-button"
                type="button"
                onClick={() => moveViewHistory(1)}
                disabled={navigationIndex >= navigationHistoryRef.current.length - 1}
                aria-label="Ir a la página siguiente"
                title="Adelante"
              >
                <ChevronRight size={18} />
              </button>
            </div>
            <div className="breadcrumb">
              <span>ESPACIO</span><span className="breadcrumb-slash">/</span>
              {activeView === "instance"
                ? `${activeInstance?.name ?? "INSTANCIA"} · CONTENIDO`
                : ({
                    play: "JUGAR",
                    instances: "INSTANCIAS",
                    explore: "EXPLORAR",
                    instance: "INSTANCIA",
                    news: "NOTICIAS",
                    notifications: "NOTIFICACIONES",
                    screenshots: "CAPTURAS",
                    profile: "PERFIL",
                    settings: "PREFERENCIAS",
                  } satisfies Record<ActiveView, string>)[activeView]}
            </div>
          </div>
        </header>

        <AnimatePresence mode="wait" initial={false}>
        <motion.div
          className={activeView === "play" ? "content play-content" : "content"}
          key={activeView}
          initial={{ opacity: 0, y: 9 }}
          animate={{ opacity: 1, y: 0 }}
          exit={{ opacity: 0, y: -5 }}
          transition={{ duration: 0.2, ease: "easeOut" }}
        >
          {activeView === "play" ? (
            <>
          <motion.section
            className={`play-hero cover-${activeInstance?.coverId ?? "forest"}`}
            style={activeInstance ? {
              "--cover-accent": activeInstance.coverAccent ?? undefined,
            } as InstanceCoverStyle : undefined}
            aria-labelledby="game-title"
            initial={{ opacity: 0, scale: 0.985 }}
            animate={{ opacity: 1, scale: 1, y: 0 }}
            transition={{ duration: 0.4, delay: 0.08 }}
          >
            <div
              className={`play-hero-cover cover-${activeInstance?.coverId ?? "forest"}`}
              style={activeInstance ? instanceCoverStyle(activeInstance) : undefined}
              aria-hidden="true"
            >
            </div>
            <div className="play-hero-shade" aria-hidden="true" />
            <div className="play-world-orb" aria-hidden="true" />
            <div className="play-hero-content">
              <div className="play-hero-top">
                <div className="play-hero-badges">
                  {activeInstance ? (
                    <button
                      className="play-loader-badge"
                      type="button"
                      onClick={() => openInstanceDetails("loader", activeInstance.id)}
                      disabled={installing || launching || running || savingInstance}
                      title="Cambiar loader en los ajustes de la instancia"
                    >
                      <Package size={13} aria-hidden="true" />
                      <span>{displayLoaderName(activeInstance.loader).toUpperCase()}</span>
                      <Pencil size={11} aria-hidden="true" />
                    </button>
                  ) : (
                    <span>SIN INSTANCIA</span>
                  )}
                </div>
              </div>
              <div className="play-hero-bottom">
                <div className="play-world-copy">
                  <h1 id="game-title">
                    {activeInstance?.name ?? (instancesLoading ? "Cargando instancias…" : "Tu próxima aventura")}
                  </h1>
                  {activeInstance ? (
                    <div className="play-world-meta">
                      <span>{formatRam(activeInstance.ramMb)} RAM</span>
                      <span>{activeModsCount === null ? "Mods: …" : `${activeModsCount} mods`}</span>
                      <span>{formatPlayTime(activeInstance.playedSeconds)} jugados</span>
                    </div>
                  ) : (
                    <p className="play-world-empty-copy">
                      {instancesLoading ? "Preparando tu biblioteca…" : "Crea una instancia para empezar a jugar."}
                    </p>
                  )}
                </div>
                <div className="play-controls">
                  <div className="play-instance-picker" ref={instancePickerRef}>
                    <button
                      className="play-instance-select"
                      type="button"
                      aria-haspopup="listbox"
                      aria-expanded={instancePickerOpen}
                      aria-controls="play-instance-options"
                      disabled={!instances.length || installing || launching || running}
                      onClick={() => setInstancePickerOpen((open) => !open)}
                    >
                      <span className="play-instance-select-copy">
                        <small>INSTANCIA ACTIVA</small>
                        <strong>{activeInstance?.name ?? "Sin instancias"}</strong>
                        {activeInstance && <span>{activeInstance.versionId} · {displayLoaderName(activeInstance.loader)}</span>}
                      </span>
                      <ChevronDown size={16} aria-hidden="true" />
                    </button>
                    {instancePickerOpen && instances.length > 0 && (
                      <div className="play-instance-options" id="play-instance-options" role="listbox" aria-label="Seleccionar instancia">
                        {instances.map((instance) => (
                          <button
                            className={instance.id === selectedInstanceId ? "play-instance-option active" : "play-instance-option"}
                            key={instance.id}
                            type="button"
                            role="option"
                            aria-selected={instance.id === selectedInstanceId}
                            onClick={() => {
                              setSelectedInstanceId(instance.id);
                              setSelectedVersion(instance.versionId);
                              setError(null);
                              setInstancePickerOpen(false);
                            }}
                          >
                            <span>
                              <strong>{instance.name}</strong>
                              <small>{instance.versionId} · {displayLoaderName(instance.loader)}</small>
                            </span>
                            {instance.id === selectedInstanceId && <Check size={16} aria-hidden="true" />}
                          </button>
                        ))}
                      </div>
                    )}
                  </div>
                  <div className="play-action-row">
                    {!activeInstance ? (
                      <button
                        className="play-button play-primary"
                        type="button"
                        onClick={() => requestInstanceCreation("new")}
                        disabled={instancesLoading}
                      >
                        {instancesLoading ? <span className="spinner" /> : <Plus size={19} />}
                        <span>{instancesLoading ? "CARGANDO…" : "CREAR INSTANCIA"}</span>
                      </button>
                    ) : (
                      <>
                        <button
                          className="play-button play-primary"
                          type="button"
                          onClick={() => installed ? void launchGame() : void installGame()}
                          disabled={launching || running || installing || (installed ? !account : versionsLoading) || savingInstance}
                          aria-busy={launching || installing}
                          title={installed && !account ? "Inicia sesión con Microsoft para jugar" : undefined}
                        >
                          {launching || installing
                            ? <span className="spinner" />
                            : installed
                              ? <Gamepad2 size={20} />
                              : <Download size={19} />}
                          <span>
                            {running ? "EN EJECUCIÓN" : launching ? "INICIANDO…" : installing ? "DESCARGANDO…" : installed ? "JUGAR" : "INSTALAR"}
                          </span>
                        </button>
                        {installed && (
                          <button
                            className="icon-button play-repair"
                            type="button"
                            onClick={() => void installGame()}
                            disabled={installing || launching || running}
                            aria-label="Verificar o reparar instalación"
                            title="Verificar o reparar instalación"
                          >
                            <RefreshCw size={17} />
                          </button>
                        )}
                      </>
                    )}
                  </div>
                  {installing && progress && (
                    <div className="play-progress" aria-live="polite">
                      <div className="progress-heading">
                        <span>Descargando archivos verificados</span>
                        <span>
                          {progress.totalBytes
                            ? `${Math.min(100, Math.round((progress.downloadedBytes / progress.totalBytes) * 100))}% · ${formatBytes(progress.speedBytesPerSecond)}/s · ${formatEta(progress.etaSeconds)}`
                            : `${progress.completed} / ${progress.total} archivos`}
                        </span>
                      </div>
                      <div
                        className="progress-track"
                        role="progressbar"
                        aria-label="Progreso de instalación"
                        aria-valuemin={0}
                        aria-valuemax={progress.totalBytes || progress.total || 1}
                        aria-valuenow={progress.totalBytes
                          ? Math.min(progress.totalBytes, progress.downloadedBytes)
                          : progress.completed}
                      >
                        <span style={{
                          width: `${progress.totalBytes
                            ? Math.min(100, (progress.downloadedBytes / progress.totalBytes) * 100)
                            : progress.total
                              ? (progress.completed / progress.total) * 100
                              : 0}%`,
                        }} />
                      </div>
                      <p>{progress.currentFile}</p>
                    </div>
                  )}
                </div>
              </div>
            </div>
          </motion.section>

          {activeInstance && logsInstanceId === activeInstance.id && (running || logs.length > 0) && (
            <div className="play-log-link-row">
              <span>{running ? "Minecraft está ejecutándose" : "Hay registros de la última sesión"}</span>
              <button type="button" className="secondary-button" onClick={() => openInstanceDetails("logs", activeInstance.id)}>
                <Terminal size={14} /> Ver logs
              </button>
            </div>
          )}
          {error && <p className="error-message play-error" role="alert">{error}</p>}
          <PlayLatestNews onOpenNews={() => navigateToView("news")} />
            </>
          ) : activeView === "instances" ? (
            <InstancesView
              instances={instances}
              versions={versions}
              versionsError={versionsError}
              versionsLoading={versionsLoading}
              selectedInstanceId={selectedInstanceId}
              createRequest={instanceCreateRequest}
              onCreateRequestHandled={clearInstanceCreateRequest}
              saving={savingInstance}
              error={error}
              signedIn={Boolean(account)}
              canLaunch={Boolean(account) && !launching && !running && !installing && !savingInstance}
              launching={launching}
              installing={installing}
              startingInstanceId={startingInstanceId}
              onClearError={() => setError(null)}
              onRetryVersions={reloadVersions}
              onSave={saveInstance}
              onDelete={removeInstance}
              onOpenFolder={openInstanceFolder}
              onPlay={playInstance}
              onSelect={(instance) => {
                setSelectedInstanceId(instance.id);
                setSelectedVersion(instance.versionId);
                navigateToView("instance");
              }}
            />
          ) : activeView === "instance" ? (
            <ModsView
              instance={activeInstance}
              onOpenInstances={() => navigateToView("instances")}
              account={account}
              versions={versions}
              versionsLoading={versionsLoading}
              saving={savingInstance}
              installed={installed}
              launching={launching}
              running={running && logsInstanceId === activeInstance?.id}
              logs={logsInstanceId === activeInstance?.id ? logs : []}
              logsRequest={instanceDetailRequest}
              onLaunch={launchGame}
              onInstall={installGame}
              onOpenFolder={openInstanceFolder}
              onSaveInstance={saveInstance}
              onDeleteInstance={async (instance) => {
                await removeInstance(instance);
                navigateToView("instances");
              }}
              error={error}
              onError={setError}
              onClearError={() => setError(null)}
              installing={installing}
              progress={progress}
              onLoaderInstallState={(next) => {
                if (next) setProgress(null);
                setInstalling(next);
              }}
              openCatalogForInstance={catalogTarget}
              onCatalogOpened={(instanceId) => {
                setCatalogTarget((target) => target?.instanceId === instanceId ? null : target);
              }}
              onInstanceUpdated={(updated) => {
                setInstances((current) => current.map((item) => item.id === updated.id ? updated : item));
              }}
            />
          ) : activeView === "news" ? (
            <NewsView />
          ) : activeView === "notifications" ? (
            <NotificationsView
              channel={updateChannel}
              onChannelChange={setUpdateChannel}
              soundEnabled={notificationSoundEnabled}
              onSoundChange={setNotificationSoundEnabled}
              releases={launcherReleases}
              update={launcherUpdate}
              progress={updateProgress}
              checking={updateChecking}
              installing={updateInstalling}
              error={updateError}
              onCheck={() => void refreshLauncherUpdates(updateChannel)}
              onInstall={() => void installLauncherUpdate()}
            />
          ) : activeView === "explore" ? (
            <ExploreView
              instances={instances}
              selectedInstanceId={selectedInstanceId}
              onSelectInstance={(instance) => {
                setSelectedInstanceId(instance.id);
                setSelectedVersion(instance.versionId);
              }}
              onInstanceUpdated={(updated) => {
                setInstances((current) => current.map((item) => item.id === updated.id ? updated : item));
              }}
              onLoaderInstallState={(next) => {
                if (next) setProgress(null);
                setInstalling(next);
              }}
              installing={installing}
              progress={progress}
              onCreateInstance={requestInstanceCreation}
            />
          ) : activeView === "screenshots" ? (
            <ScreenshotsView instance={activeInstance} />
          ) : activeView === "profile" ? (
            <ProfileView
              account={account}
              savedAccounts={savedAccounts}
              sessionStatus={sessionStatus}
              authError={authError}
              switchingAccountId={switchingAccountId}
              onSwitchAccount={switchAccount}
              onRetryAccounts={reloadSavedAccounts}
              onSignOut={signOut}
              onSignIn={signIn}
              onRefreshProfile={refreshMinecraftProfile}
              onSetActiveCape={updateActiveCape}
              onSetSkinModel={applyCurrentSkinModel}
              skinUploading={skinUploading}
              skinError={skinError}
              onUseSkin={applyLibrarySkin}
              signingIn={signingIn}
              loading={loading}
            />
          ) : (
            <PreferencesView
              accentColor={accentColor}
              onAccentChange={setAccentColor}
              mascotEnabled={mascotEnabled}
              onMascotChange={setMascotEnabled}
            />
          )}
        </motion.div>
        </AnimatePresence>
      </section>
      {mascotEnabled && (
        <ArtemisPet
          busy={installing || launching}
          reducedMotion={prefersReducedMotion === true}
          progress={progress
            ? Math.min(1, progress.totalBytes
              ? progress.downloadedBytes / progress.totalBytes
              : progress.total
                ? progress.completed / progress.total
                : 0)
            : null}
          activeView={activeView}
          onError={setError}
        />
      )}
    </main>
    </MotionConfig>
  );
}

function NewsView() {
  const [items, setItems] = useState<JavaNewsItem[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [filter, setFilter] = useState<"all" | "release" | "snapshot">("all");
  const [selectedItem, setSelectedItem] = useState<JavaNewsItem | null>(null);
  const [article, setArticle] = useState<string | null>(null);
  const [articleLoading, setArticleLoading] = useState(false);
  const [articleError, setArticleError] = useState<string | null>(null);
  const visibleItems = items.filter((item) =>
    filter === "all" || (filter === "release" ? item.kind === "release" : item.kind !== "release"),
  );

  async function loadNews() {
    setLoading(true);
    setError(null);
    try {
      setItems(await invoke<JavaNewsItem[]>("get_java_news"));
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setLoading(false);
    }
  }

  useEffect(() => {
    void loadNews();
  }, []);

  useEffect(() => {
    if (!selectedItem) return;
    const closeOnEscape = (event: KeyboardEvent) => {
      if (event.key === "Escape") setSelectedItem(null);
    };
    window.addEventListener("keydown", closeOnEscape);
    return () => window.removeEventListener("keydown", closeOnEscape);
  }, [selectedItem]);

  async function openArticle(item: JavaNewsItem) {
    setSelectedItem(item);
    setArticle(null);
    setArticleError(null);
    setArticleLoading(true);
    try {
      setArticle(await invoke<string>("get_java_news_details", { contentPath: item.contentPath }));
    } catch (reason) {
      setArticleError(errorMessage(reason));
    } finally {
      setArticleLoading(false);
    }
  }

  return (
    <section className="utility-view" aria-labelledby="news-title">
      <div className="page-toolbar news-toolbar">
        <div><h1 id="news-title">Noticias</h1><p>Novedades oficiales de Minecraft Java Edition.</p></div>
        <button className="quiet-button" type="button" onClick={() => void loadNews()} disabled={loading}>
          {loading ? <span className="spinner" /> : <RefreshCw size={15} />} Actualizar
        </button>
      </div>
      <div className="news-filters" role="group" aria-label="Filtrar noticias">
        {([
          ["all", "Todas"],
          ["release", "Lanzamientos"],
          ["snapshot", "Snapshots"],
        ] as const).map(([value, label]) => (
          <button
            className={filter === value ? "active" : ""}
            type="button"
            key={value}
            aria-pressed={filter === value}
            onClick={() => setFilter(value)}
          >
            {label}
          </button>
        ))}
      </div>
      {error && <div className="utility-error" role="alert">{error}</div>}
      {loading && !items.length && <div className="utility-loading"><span className="spinner" /> Cargando noticias oficiales…</div>}
      {!loading && !error && !visibleItems.length && <p className="muted-copy utility-empty">No hay noticias en esta categoría.</p>}
      <div className="news-grid">
        {visibleItems.map((item) => (
          <article
            className="news-card"
            key={`${item.version}:${item.date}`}
            role="button"
            tabIndex={0}
            aria-label={`Leer la noticia completa: ${item.title}`}
            onClick={() => void openArticle(item)}
            onKeyDown={(event) => {
              if (event.key === "Enter" || event.key === " ") {
                event.preventDefault();
                void openArticle(item);
              }
            }}
          >
            <div className={item.kind === "release" ? "news-card-art release" : "news-card-art snapshot"} aria-hidden="true">
              <span>{item.version}</span>
            </div>
            <div className="news-card-body">
              <div className="news-card-meta">
                <span className={item.kind === "release" ? "news-type release" : "news-type"}>
                  {item.kind === "release" ? "LANZAMIENTO" : "SNAPSHOT"}
                </span>
                <time dateTime={item.date}>{formatNewsDate(item.date)}</time>
              </div>
              <h2>{item.title}</h2>
              <p className="news-summary">{item.summary}</p>
              <span className="news-read-more">Leer noticia completa <ArrowUpRight size={14} /></span>
            </div>
          </article>
        ))}
      </div>
      <p className="news-source">Fuente: notas de versión oficiales de Minecraft Java Edition.</p>
      {selectedItem && (
        <div className="confirm-overlay news-article-overlay" onMouseDown={(event) => {
          if (event.target === event.currentTarget) setSelectedItem(null);
        }}>
          <article className="news-article-dialog" role="dialog" aria-modal="true" aria-labelledby="news-article-title">
            <button className="catalog-close-button" type="button" aria-label="Cerrar noticia" onClick={() => setSelectedItem(null)}><X size={17} /></button>
            <span className="news-type">{selectedItem.kind === "release" ? "LANZAMIENTO" : "SNAPSHOT"} · {formatNewsDate(selectedItem.date)}</span>
            <h2 id="news-article-title">{selectedItem.title}</h2>
            {articleLoading && <div className="utility-loading"><span className="spinner" /> Cargando noticia completa…</div>}
            {articleError && <p className="utility-error" role="alert">{articleError}</p>}
            {article && <div className="news-article-body">{renderNewsArticle(article)}</div>}
          </article>
        </div>
      )}
    </section>
  );
}

function renderNewsArticle(markup: string): ReactNode[] {
  const document = new DOMParser().parseFromString(markup, "text/html");
  const allowedTags = new Set(["P", "H1", "H2", "H3", "UL", "OL", "LI", "STRONG", "B", "EM", "I", "BR"]);
  const renderNode = (node: ChildNode, key: string): ReactNode => {
    if (node.nodeType === Node.TEXT_NODE) return node.textContent;
    if (!(node instanceof HTMLElement) || !allowedTags.has(node.tagName)) {
      return Array.from(node.childNodes).map((child, index) => renderNode(child, `${key}-${index}`));
    }
    const children = Array.from(node.childNodes).map((child, index) => renderNode(child, `${key}-${index}`));
    const props = { key };
    switch (node.tagName) {
      case "P": return <p {...props}>{children}</p>;
      case "H1": return <h3 {...props}>{children}</h3>;
      case "H2": return <h3 {...props}>{children}</h3>;
      case "H3": return <h4 {...props}>{children}</h4>;
      case "UL": return <ul {...props}>{children}</ul>;
      case "OL": return <ol {...props}>{children}</ol>;
      case "LI": return <li {...props}>{children}</li>;
      case "STRONG":
      case "B": return <strong {...props}>{children}</strong>;
      case "EM":
      case "I": return <em {...props}>{children}</em>;
      case "BR": return <br {...props} />;
      default: return children;
    }
  };
  return Array.from(document.body.childNodes).map((node, index) => renderNode(node, `article-${index}`));
}

function NotificationsView({
  channel,
  onChannelChange,
  soundEnabled,
  onSoundChange,
  releases,
  update,
  progress,
  checking,
  installing,
  error,
  onCheck,
  onInstall,
}: {
  channel: UpdateChannel;
  onChannelChange: (channel: UpdateChannel) => void;
  soundEnabled: boolean;
  onSoundChange: (enabled: boolean) => void;
  releases: LauncherRelease[];
  update: LauncherUpdate | null;
  progress: LauncherUpdateProgress | null;
  checking: boolean;
  installing: boolean;
  error: string | null;
  onCheck: () => void;
  onInstall: () => void;
}) {
  const percent = progress?.total ? Math.min(100, (progress.downloaded / progress.total) * 100) : null;

  return (
    <section className="utility-view notifications-view" aria-labelledby="notifications-title">
      <div className="page-toolbar notifications-toolbar">
        <div>
          <p className="eyebrow"><Bell size={13} /> CENTRO DE ACTIVIDAD</p>
          <h1 id="notifications-title">Notificaciones</h1>
          <p>Actualizaciones del launcher, canales y notas de versión.</p>
        </div>
        <div className="notifications-toolbar-actions">
          <button
            className="quiet-button notifications-sound-toggle"
            type="button"
            aria-label="Sonido de notificaciones"
            aria-pressed={soundEnabled}
            title={soundEnabled ? "Desactivar sonido" : "Activar sonido"}
            onClick={() => onSoundChange(!soundEnabled)}
          >
            {soundEnabled ? <Volume2 size={15} /> : <VolumeX size={15} />}
            {soundEnabled ? "Sonido" : "Silencio"}
          </button>
          <label className="update-channel-picker">
            <span>Canal</span>
            <select
              value={channel}
              onChange={(event) => onChannelChange(event.target.value === "beta" ? "beta" : "stable")}
              aria-label="Canal de actualizaciones"
              disabled={Boolean(update?.critical) || installing}
              title={update?.critical ? "El canal está bloqueado hasta instalar la actualización crítica." : undefined}
            >
              <option value="stable">Stable</option>
              <option value="beta">Beta</option>
            </select>
          </label>
          <button className="quiet-button notifications-check-button" type="button" onClick={onCheck} disabled={checking || installing}>
            {checking ? <span className="spinner" /> : <RefreshCw size={15} />} Comprobar
          </button>
        </div>
      </div>

      {error && <p className="error-message notifications-error" role="alert">{error}</p>}

      {update && (
        <article className={`launcher-update-card${update.critical ? " is-critical" : ""}`}>
          <div className="launcher-update-icon"><Download size={18} /></div>
          <div className="launcher-update-copy">
            <div className="launcher-update-heading">
              <div>
                <span className="update-status-label">{update.critical ? "ACTUALIZACIÓN CRÍTICA" : "ACTUALIZACIÓN DISPONIBLE"}</span>
                <h2>Aether Launcher {update.version}</h2>
              </div>
              <span className="update-channel-badge">{channel.toUpperCase()}</span>
            </div>
            <p>{update.notes?.replace(/^\[CRITICAL\]\s*/, "") || "Mejoras y correcciones para Aether Launcher."}</p>
            {installing && (
              <div className="launcher-update-progress" aria-live="polite">
                <div className="launcher-update-progress-track">
                  <span
                    className={percent === null ? "indeterminate" : ""}
                    style={percent === null ? undefined : { width: `${percent}%` }}
                  />
                </div>
                <small>
                  {percent === null
                    ? `${formatBytes(progress?.downloaded ?? 0)} descargados`
                    : `${Math.round(percent)}% · ${formatBytes(progress?.downloaded ?? 0)} de ${formatBytes(progress?.total ?? 0)}`}
                </small>
              </div>
            )}
            <div className="launcher-update-actions">
              <button className="catalog-search-button" type="button" onClick={onInstall} disabled={installing}>
                {installing ? <><span className="spinner" /> Instalando…</> : <><Download size={14} /> {update.critical ? "Instalar actualización obligatoria" : "Descargar e instalar"}</>}
              </button>
              <span>Las instancias y sus archivos no se modifican.</span>
            </div>
          </div>
        </article>
      )}

      <div className="release-history-heading">
        <div><h2>Historial de versiones</h2><p>Notas publicadas en GitHub Releases para el canal {channel}.</p></div>
        <span>{releases.length} {releases.length === 1 ? "versión" : "versiones"}</span>
      </div>
      {releases.length ? (
        <div className="release-history-list">
          {releases.map((release) => (
            <article className="release-history-card" key={release.tagName}>
              <div className="release-history-meta">
                <span className={`release-channel-mark${release.prerelease ? " beta" : ""}`}>
                  {release.prerelease ? "BETA" : "STABLE"}
                </span>
                <time dateTime={release.publishedAt ?? undefined}>
                  {release.publishedAt ? formatNewsDate(release.publishedAt) : "Fecha no disponible"}
                </time>
              </div>
              <h3>{release.name}</h3>
              <p className="release-tag">{release.tagName}</p>
              <p className="release-notes">{release.body || "Sin notas de versión."}</p>
            </article>
          ))}
        </div>
      ) : !checking ? (
        <div className="release-history-empty">
          <div className="notifications-empty-icon"><Bell size={19} /></div>
          <h3>No hay versiones publicadas en este canal</h3>
          <p>Cuando se publique una release, aquí aparecerán sus cambios y las actualizaciones disponibles.</p>
        </div>
      ) : (
        <div className="release-history-empty"><span className="spinner" /> Consultando versiones…</div>
      )}
    </section>
  );
}

function PlayLatestNews({ onOpenNews }: { onOpenNews: () => void }) {
  const [item, setItem] = useState<JavaNewsItem | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [request, setRequest] = useState(0);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setError(null);
    invoke<JavaNewsItem[]>("get_java_news")
      .then((items) => {
        if (active) setItem(items[0] ?? null);
      })
      .catch((reason: unknown) => {
        if (active) setError(errorMessage(reason));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [request]);

  return (
    <div className="play-latest-news">
      <span className="play-news-label">NOVEDADES</span>
      {loading ? (
        <span className="play-news-status">Cargando novedades…</span>
      ) : error ? (
        <>
          <span className="play-news-status" role="status">No se pudieron cargar las noticias.</span>
          <button className="play-news-retry" type="button" onClick={() => setRequest((current) => current + 1)}>
            Reintentar
          </button>
        </>
      ) : item ? (
        <button className="play-news-link" type="button" onClick={onOpenNews} title={item.title}>
          <strong>{item.title}</strong>
          <span>{item.version}</span>
          <ArrowUpRight size={14} aria-hidden="true" />
        </button>
      ) : (
        <button className="play-news-link" type="button" onClick={onOpenNews}>
          <strong>No hay noticias disponibles ahora.</strong>
          <ArrowUpRight size={14} aria-hidden="true" />
        </button>
      )}
    </div>
  );
}

type ExploreSource = "all" | "modrinth" | "curseforge";

function ExploreView({
  instances,
  selectedInstanceId,
  onSelectInstance,
  onInstanceUpdated,
  onLoaderInstallState,
  installing,
  progress,
  onCreateInstance,
}: {
  instances: GameInstance[];
  selectedInstanceId: string;
  onSelectInstance: (instance: GameInstance) => void;
  onInstanceUpdated: (instance: GameInstance) => void;
  onLoaderInstallState: (installing: boolean) => void;
  installing: boolean;
  progress: InstallProgress | null;
  onCreateInstance: (tab: InstanceModalTab) => void;
}) {
  const [source, setSource] = useState<ExploreSource>("modrinth");
  const [projectType, setProjectType] = useState<CatalogProjectType>("mod");
  const [instanceId, setInstanceId] = useState(selectedInstanceId);
  const [query, setQuery] = useState("");
  const [submittedQuery, setSubmittedQuery] = useState("");
  const [requestId, setRequestId] = useState(0);
  const [results, setResults] = useState<ModSearchResult[]>([]);
  const [loading, setLoading] = useState(false);
  const [catalogError, setCatalogError] = useState<string | null>(null);
  const [curseForgeKeyRequired, setCurseForgeKeyRequired] = useState(false);
  const [pendingInstall, setPendingInstall] = useState<ModSearchResult | null>(null);
  const [installTargetId, setInstallTargetId] = useState("");
  const [modVersions, setModVersions] = useState<ModVersion[]>([]);
  const [selectedModVersionId, setSelectedModVersionId] = useState("");
  const [modVersionsLoading, setModVersionsLoading] = useState(false);
  const [installingProjectId, setInstallingProjectId] = useState<string | null>(null);
  const [installError, setInstallError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const instance = instances.find((entry) => entry.id === instanceId) ?? instances[0] ?? null;
  const compatibleInstances = instances.filter((entry) =>
    entry.versionId === instance?.versionId
    && (projectType === "resourcepack" || Boolean(instance?.loader && entry.loader === instance.loader)),
  );
  const installTarget = compatibleInstances.find((entry) => entry.id === installTargetId) ?? null;
  const canInstall = compatibleInstances.length > 0;

  useEffect(() => {
    if (!pendingInstall || !["mod", "resourcepack"].includes(projectType) || !installTarget) {
      setModVersions([]);
      setSelectedModVersionId("");
      return;
    }
    let active = true;
    setModVersionsLoading(true);
    setInstallError(null);
    invoke<ModVersion[]>("list_mod_versions", {
      source: pendingInstall.source,
      projectId: pendingInstall.projectId,
      minecraftVersion: installTarget.versionId,
      loader: projectType === "resourcepack" ? null : installTarget.loader,
      projectType,
    })
      .then((versions) => {
        if (!active) return;
        setModVersions(versions);
        setSelectedModVersionId(versions[0]?.versionId ?? "");
        if (!versions.length) setInstallError("No hay versiones descargables compatibles con esta instancia.");
      })
      .catch((reason: unknown) => {
        if (active) setInstallError(errorMessage(reason));
      })
      .finally(() => {
        if (active) setModVersionsLoading(false);
      });
    return () => {
      active = false;
    };
  }, [pendingInstall?.projectId, pendingInstall?.source, projectType, installTarget?.id, installTarget?.versionId, installTarget?.loader]);

  useEffect(() => {
    if (projectType === "resourcepack" && source !== "modrinth") setSource("modrinth");
  }, [projectType, source]);

  useEffect(() => {
    if (!instances.length) {
      setInstanceId("");
      return;
    }
    const preferred = instances.find((entry) => entry.id === selectedInstanceId);
    const currentExists = instances.some((entry) => entry.id === instanceId);
    const nextId = preferred?.id ?? (currentExists ? instanceId : instances[0].id);
    if (nextId !== instanceId) setInstanceId(nextId);
  }, [instances, instanceId, selectedInstanceId]);

  useEffect(() => {
    if (!instance) {
      setResults([]);
      setLoading(false);
      setCatalogError(null);
      return;
    }
    let active = true;
    const sources: Array<"modrinth" | "curseforge"> = projectType === "resourcepack"
      ? ["modrinth"]
      : source === "all"
      ? ["modrinth", "curseforge"]
      : [source];
    setResults([]);
    setLoading(true);
    setCatalogError(null);
    setCurseForgeKeyRequired(false);
    setNotice(null);
    setPendingInstall(null);
    setInstallError(null);

    void Promise.allSettled(sources.map((provider) => invoke<ModSearchResult[]>("search_mods", {
      source: provider,
      query: submittedQuery,
      minecraftVersion: instance.versionId,
      loader: projectType === "resourcepack" ? null : instance.loader,
      projectType,
    }))).then((responses) => {
      if (!active) return;
      const discovered: ModSearchResult[] = [];
      const failures: string[] = [];
      responses.forEach((response, index) => {
        if (response.status === "fulfilled") {
          discovered.push(...response.value);
          return;
        }
        const message = errorMessage(response.reason);
        if (sources[index] === "curseforge" && message.includes("falta CURSEFORGE_API_KEY")) {
          setCurseForgeKeyRequired(true);
        } else {
          failures.push(`${sources[index] === "curseforge" ? "CurseForge" : "Modrinth"}: ${message}`);
        }
      });
      setResults(discovered.sort((left, right) => right.downloads - left.downloads));
      if (failures.length) setCatalogError(failures.join(" "));
    }).finally(() => {
      if (active) setLoading(false);
    });
    return () => {
      active = false;
    };
  }, [instance?.id, instance?.versionId, instance?.loader, source, projectType, submittedQuery, requestId]);

  useEffect(() => {
    const normalizedQuery = query.trim();
    if (normalizedQuery.length === 1 || normalizedQuery === submittedQuery) return;
    const timer = window.setTimeout(() => {
      setSubmittedQuery(normalizedQuery);
      setRequestId((current) => current + 1);
    }, 320);
    return () => window.clearTimeout(timer);
  }, [query, submittedQuery]);

  function submitSearch(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const normalizedQuery = query.trim();
    if (normalizedQuery.length === 1) {
      setCatalogError("Escribe al menos 2 caracteres o deja la búsqueda vacía para ver los populares.");
      return;
    }
    setSubmittedQuery(normalizedQuery);
    setRequestId((current) => current + 1);
  }

  async function installSelected() {
    if (!pendingInstall || !installTarget || installingProjectId) return;
    setInstallingProjectId(pendingInstall.projectId);
    setInstallError(null);
    setNotice(null);
    const isModpack = projectType === "modpack";
    if (isModpack) onLoaderInstallState(true);
    try {
      if (isModpack) {
        const result = await invoke<{ instance: GameInstance; installedFiles: number }>("install_modpack", {
          instanceId: installTarget.id,
          source: pendingInstall.source,
          projectId: pendingInstall.projectId,
          loader: installTarget.loader,
        });
        onInstanceUpdated(result.instance);
        onSelectInstance(result.instance);
        setNotice(`Modpack instalado en ${result.instance.name}: ${result.installedFiles} archivos.`);
      } else if (projectType === "resourcepack") {
        const message = await invoke<string>("install_resource_pack", {
          instanceId: installTarget.id,
          projectId: pendingInstall.projectId,
          minecraftVersion: installTarget.versionId,
          versionId: selectedModVersionId,
        });
        onSelectInstance(installTarget);
        setNotice(message);
      } else {
        const message = await invoke<string>("install_mod", {
          instanceId: installTarget.id,
          source: pendingInstall.source,
          projectId: pendingInstall.projectId,
          minecraftVersion: installTarget.versionId,
          loader: installTarget.loader,
          versionId: selectedModVersionId,
          iconUrl: pendingInstall.iconUrl,
        });
        onSelectInstance(installTarget);
        setNotice(message);
      }
      setPendingInstall(null);
    } catch (reason) {
      setInstallError(errorMessage(reason));
    } finally {
      setInstallingProjectId(null);
      if (isModpack) onLoaderInstallState(false);
    }
  }

  return (
    <section className="utility-view explore-view" aria-labelledby="explore-title">
      <div className="page-toolbar">
        <div><h1 id="explore-title">Explorar</h1><p>Mods y modpacks compatibles con tus instancias.</p></div>
      </div>
      {instances.length === 0 ? (
        <div className="utility-empty-card explore-empty">
          <LayoutGrid size={24} />
          <h2>Explora un modpack para empezar</h2>
          <p>Elige la versión y el loader; después podrás buscar un modpack compatible y crear tu instancia desde aquí.</p>
          <div className="explore-empty-actions">
            <button className="create-instance-button" type="button" onClick={() => onCreateInstance("catalog")}>
              <Search size={15} /> Crear y explorar modpacks
            </button>
            <button className="secondary-button" type="button" onClick={() => onCreateInstance("new")}>
              <Plus size={15} /> Crear desde cero
            </button>
          </div>
        </div>
      ) : (
        <>
          <section className="explore-controls account-card" aria-label="Filtros del catálogo">
            <div className="explore-target-row">
              <div className="explore-target-icon">{projectType === "resourcepack" ? <ImageIcon size={18} /> : <Gamepad2 size={18} />}</div>
              <div className="explore-instance-select">
                <span>Explorar para</span>
                <AppSelect
                  className="explore-instance-picker"
                  ariaLabel="Instancia para explorar"
                  value={instance?.id ?? ""}
                  options={instances.map((entry) => ({
                    value: entry.id,
                    label: entry.name,
                    detail: `${entry.versionId} · ${displayLoaderName(entry.loader)}`,
                  }))}
                  onChange={(instanceId) => {
                    const selected = instances.find((entry) => entry.id === instanceId);
                    if (selected) {
                      setInstanceId(selected.id);
                      onSelectInstance(selected);
                    }
                  }}
                />
              </div>
              {instance && (
                <span className={instance.loader ? "explore-compatibility-badge" : "explore-compatibility-badge needs-loader"}>
                  <ShieldCheck size={13} />
                  {instance.loader ? `${instance.versionId} · ${displayLoaderName(instance.loader)}` : "Loader pendiente"}
                </span>
              )}
            </div>
            <div className="explore-filter-row">
              <div className="explore-source-toggle" role="group" aria-label="Fuente del catálogo">
                {(projectType === "resourcepack"
                  ? ([["modrinth", "Modrinth"]] as const)
                  : ([["all", "Todos"], ["modrinth", "Modrinth"], ["curseforge", "CurseForge"]] as const)
                ).map(([value, label]) => (
                  <button className={source === value ? "active" : ""} type="button" key={value} onClick={() => setSource(value)} aria-pressed={source === value} disabled={loading || installing}>
                    {label}
                  </button>
                ))}
              </div>
              <div className="explore-kind-toggle" role="group" aria-label="Tipo de contenido">
                <button className={projectType === "mod" ? "active" : ""} type="button" onClick={() => setProjectType("mod")} aria-pressed={projectType === "mod"} disabled={loading || installing}><Package size={14} /> Mods</button>
                <button className={projectType === "modpack" ? "active" : ""} type="button" onClick={() => setProjectType("modpack")} aria-pressed={projectType === "modpack"} disabled={loading || installing}><LayoutGrid size={14} /> Modpacks</button>
                <button className={projectType === "resourcepack" ? "active" : ""} type="button" onClick={() => setProjectType("resourcepack")} aria-pressed={projectType === "resourcepack"} disabled={loading || installing}><ImageIcon size={14} /> Resource packs</button>
              </div>
            </div>
            <form className="mod-search-form explore-search-form" onSubmit={submitSearch}>
              <label className="sr-only" htmlFor="explore-query">Buscar contenido de Minecraft</label>
              <div className="catalog-search-field">
                <Search size={16} aria-hidden="true" />
                <input id="explore-query" value={query} onChange={(event) => setQuery(event.target.value)} placeholder={`Buscar ${projectType === "modpack" ? "modpacks" : projectType === "resourcepack" ? "resource packs" : "mods"}…`} maxLength={120} disabled={installing} />
              </div>
              <button className="catalog-search-button" type="submit" disabled={loading || installing || query.trim().length === 1}>
                {loading ? <span className="spinner" /> : <Search size={16} />} <span>{loading ? "Buscando…" : "Buscar"}</span>
              </button>
            </form>
            {!instance?.loader && projectType !== "resourcepack" && <p className="catalog-compatibility-note" role="status">Puedes explorar esta versión, pero necesitas Fabric, Forge, NeoForge o Quilt para instalar mods y modpacks.</p>}
          </section>

          {curseForgeKeyRequired && (
            <div className="curseforge-unavailable-notice" role="status">
              <span>CurseForge no está configurado en esta instalación. El desarrollador debe configurar su clave o habilitar un proxy seguro.</span>
            </div>
          )}

          {catalogError && <p className="error-message explore-error" role="alert">{catalogError}</p>}
          {notice && <p className="success-message instance-detail-notice" role="status">{notice}</p>}
          {installing && progress && (
            <div className="install-progress loader-progress" aria-live="polite">
              <div className="progress-heading">
                <span>Instalando en {instance?.name}</span>
                <span>{progress.totalBytes ? `${Math.min(100, Math.round((progress.downloadedBytes / progress.totalBytes) * 100))}% · ${formatBytes(progress.speedBytesPerSecond)}/s · ${formatEta(progress.etaSeconds)}` : `${progress.completed} / ${progress.total} archivos`}</span>
              </div>
              <div className="progress-track" role="progressbar" aria-label="Progreso de instalación" aria-valuemin={0} aria-valuemax={progress.totalBytes || progress.total || 1} aria-valuenow={progress.totalBytes ? Math.min(progress.totalBytes, progress.downloadedBytes) : progress.completed}>
                <span style={{ width: `${progress.totalBytes ? Math.min(100, (progress.downloadedBytes / progress.totalBytes) * 100) : progress.total ? (progress.completed / progress.total) * 100 : 0}%` }} />
              </div>
              <p>{progress.currentFile}</p>
            </div>
          )}

          <section className="explore-results" aria-label={projectType === "modpack" ? "Modpacks encontrados" : projectType === "resourcepack" ? "Resource packs encontrados" : "Mods encontrados"} aria-live="polite">
            <div className="explore-results-heading">
              <div><span className="eyebrow"><span className="eyebrow-line" /> {projectType === "modpack" ? "MODPACKS" : projectType === "resourcepack" ? "RESOURCE PACKS" : "MODS"}</span><h2>{submittedQuery ? `Resultados para “${submittedQuery}”` : projectType === "modpack" ? "Modpacks destacados" : projectType === "resourcepack" ? "Resource packs populares" : "Mods populares"}</h2></div>
              <span>{loading ? "Cargando…" : `${results.length} resultados`}</span>
            </div>
            <AnimatePresence mode="wait" initial={false}>
              {loading ? (
                <motion.div
                  key={`loading-${source}-${projectType}`}
                  className="explore-loading"
                  role="status"
                  initial={{ opacity: 0, y: 7 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -5 }}
                  transition={{ duration: 0.16 }}
                >
                  <span className="spinner" /> Cargando recomendaciones de los catálogos…
                </motion.div>
              ) : results.length > 0 ? (
                <motion.div
                  key={`results-${source}-${projectType}-${instance?.id ?? ""}`}
                  className="explore-result-grid"
                  initial={{ opacity: 0, y: 8 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0, y: -5 }}
                  transition={{ duration: 0.18, ease: "easeOut" }}
                >
                {results.map((result, index) => (
                  <motion.article
                    className="explore-result-card"
                    key={`${result.source}:${result.projectId}`}
                    initial={{ opacity: 0, y: 8 }}
                    animate={{ opacity: 1, y: 0 }}
                    transition={{ duration: 0.18, delay: Math.min(index * 0.035, 0.24) }}
                  >
                    <div className="explore-result-art">
                      {result.iconUrl ? <img src={result.iconUrl} alt="" loading="lazy" /> : <Package size={23} />}
                      <span className={`provider-badge provider-${result.source}`}>{result.source === "curseforge" ? "CURSEFORGE" : "MODRINTH"}</span>
                    </div>
                    <div className="explore-result-copy">
                      <h3 title={result.title}>{result.title}</h3>
                      <p>{result.description || "Sin descripción disponible."}</p>
                      <div className="explore-result-meta"><span>{result.downloads.toLocaleString()} descargas</span><span>
                        {instance?.versionId} · {projectType === "resourcepack" ? "sin loader" : instance?.loader ?? "loader requerido"}
                      </span></div>
                    </div>
                    <button
                      className="explore-install-button"
                      type="button"
                      disabled={!canInstall || installing || loading}
                      title={canInstall ? "Elegir una instancia compatible" : projectType === "resourcepack" ? "No hay una instancia con esta versión de Minecraft" : "Selecciona una instancia con loader para instalar"}
                      onClick={() => {
                        setPendingInstall(result);
                        setInstallTargetId(instance?.id ?? compatibleInstances[0]?.id ?? "");
                        setInstallError(null);
                      }}
                    >
                      <Plus size={15} /> {canInstall ? "Instalar" : "No compatible"}
                    </button>
                  </motion.article>
                ))}
                </motion.div>
              ) : !catalogError && !curseForgeKeyRequired ? (
                <motion.div
                  key={`empty-${source}-${projectType}`}
                  className="catalog-empty"
                  initial={{ opacity: 0, y: 6 }}
                  animate={{ opacity: 1, y: 0 }}
                  exit={{ opacity: 0 }}
                  transition={{ duration: 0.16 }}
                >
                  <Search size={20} /><strong>No encontramos contenido</strong><span>Prueba otra búsqueda o cambia de fuente o categoría.</span>
                </motion.div>
              ) : null}
            </AnimatePresence>
          </section>
        </>
      )}

      {pendingInstall && (
        <div className="confirm-overlay">
          <section className="confirm-dialog catalog-target-dialog" role="dialog" aria-modal="true" aria-labelledby="catalog-target-title">
            <div className="catalog-target-icon"><Download size={17} /></div>
            <h2 id="catalog-target-title">¿En qué instancia lo instalamos?</h2>
            <p>{pendingInstall.title} se instalará solo en la instancia que selecciones. Se muestran únicamente las compatibles con Minecraft {instance?.versionId}{projectType === "resourcepack" ? "." : ` y ${instance?.loader}.`}</p>
            <div className="catalog-target-list" role="group" aria-label="Instancias compatibles">
              {compatibleInstances.map((candidate) => (
                <button className={installTargetId === candidate.id ? "selected" : ""} type="button" key={candidate.id} onClick={() => setInstallTargetId(candidate.id)} aria-pressed={installTargetId === candidate.id}>
                  <span><strong>{candidate.name}</strong><small>{candidate.versionId} · {candidate.loader}</small></span>
                  {candidate.id === installTargetId && <ShieldCheck size={16} />}
                </button>
              ))}
            </div>
            {(projectType === "mod" || projectType === "resourcepack") && (
              <label className="catalog-version-picker">
                <span>{projectType === "resourcepack" ? "Versión del resource pack" : "Versión del mod"}</span>
                <select
                  value={selectedModVersionId}
                  onChange={(event) => setSelectedModVersionId(event.target.value)}
                  disabled={modVersionsLoading || Boolean(installingProjectId) || !modVersions.length}
                >
                  {modVersionsLoading && <option value="">Cargando versiones compatibles…</option>}
                  {!modVersionsLoading && !modVersions.length && <option value="">No hay versiones compatibles</option>}
                  {modVersions.map((version) => (
                    <option key={version.versionId} value={version.versionId}>
                      {version.version}{version.publishedAt ? ` · ${formatNewsDate(version.publishedAt)}` : ""}
                    </option>
                  ))}
                </select>
              </label>
            )}
            {installError && <p className="error-message confirm-dialog-error" role="alert">{installError}</p>}
            <div className="confirm-dialog-actions">
              <button className="secondary-button" type="button" disabled={Boolean(installingProjectId)} onClick={() => setPendingInstall(null)}>Cancelar</button>
              <button className="create-instance-button" type="button" disabled={!installTarget || Boolean(installingProjectId) || modVersionsLoading || (projectType !== "modpack" && !selectedModVersionId)} onClick={() => void installSelected()}>
                {installingProjectId ? <span className="spinner" /> : <Download size={14} />}
                {installingProjectId ? "Instalando…" : projectType === "modpack" ? "Importar aquí" : "Instalar aquí"}
              </button>
            </div>
          </section>
        </div>
      )}
    </section>
  );
}

function ScreenshotsView({ instance }: { instance: GameInstance | null }) {
  const [screenshots, setScreenshots] = useState<ScreenshotInfo[]>([]);
  const [selected, setSelected] = useState<ScreenshotImage | null>(null);
  const [loading, setLoading] = useState(false);
  const [opening, setOpening] = useState(false);
  const [error, setError] = useState<string | null>(null);

  async function reload() {
    if (!instance) return;
    setLoading(true);
    setError(null);
    try {
      const entries = await invoke<ScreenshotInfo[]>("list_screenshots", { instanceId: instance.id });
      setScreenshots(entries);
      if (selected && !entries.some((entry) => entry.filename === selected.filename)) setSelected(null);
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setLoading(false);
    }
  }

  async function selectScreenshot(filename: string) {
    if (!instance) return;
    setOpening(true);
    setError(null);
    try {
      setSelected(await invoke<ScreenshotImage>("read_screenshot", {
        instanceId: instance.id,
        filename,
      }));
    } catch (reason) {
      setError(errorMessage(reason));
    } finally {
      setOpening(false);
    }
  }

  useEffect(() => {
    setScreenshots([]);
    setSelected(null);
    setError(null);
    if (!instance) {
      setLoading(false);
      return;
    }
    let active = true;
    setLoading(true);
    invoke<ScreenshotInfo[]>("list_screenshots", { instanceId: instance.id })
      .then((entries) => {
        if (active) setScreenshots(entries);
      })
      .catch((reason: unknown) => {
        if (active) setError(errorMessage(reason));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [instance?.id]);

  return (
    <section className="utility-view" aria-labelledby="screenshots-title">
      <div className="utility-heading">
        <div>
          <p className="eyebrow"><span className="eyebrow-line" /> RECUERDOS DE TUS MUNDOS</p>
          <h1 id="screenshots-title">Capturas<br /><span>de pantalla.</span></h1>
          <p className="welcome-copy">
            {instance ? `Imágenes guardadas por Minecraft en ${instance.name}.` : "Selecciona una instancia para ver sus capturas."}
          </p>
        </div>
        <button className="secondary-button" type="button" onClick={() => void reload()} disabled={!instance || loading}>
          {loading ? <span className="spinner" /> : <RefreshCw size={15} />} Actualizar
        </button>
      </div>
      {error && <div className="utility-error" role="alert">{error}</div>}
      {!instance ? (
        <div className="utility-empty-card"><Camera size={22} /><p>No hay una instancia seleccionada.</p></div>
      ) : (
        <div className="screenshot-layout">
          <div className="screenshot-grid" aria-label="Capturas disponibles">
            {screenshots.map((screenshot) => (
              <button
                className={selected?.filename === screenshot.filename ? "screenshot-item selected" : "screenshot-item"}
                key={screenshot.filename}
                type="button"
                onClick={() => void selectScreenshot(screenshot.filename)}
                aria-label={`Ver ${screenshot.filename}`}
              >
                <Camera size={18} />
                <span>{screenshot.filename}</span>
                <small>{formatBytes(screenshot.sizeBytes)} · {formatNewsDate(new Date(screenshot.modifiedAt * 1000).toISOString())}</small>
              </button>
            ))}
            {!loading && screenshots.length === 0 && (
              <div className="utility-empty-card"><Camera size={22} /><p>Aún no hay capturas en esta instancia.</p></div>
            )}
          </div>
          <div className="screenshot-preview" aria-live="polite">
            {selected ? (
              <>
                <img
                  src={`data:${selected.mimeType};base64,${selected.dataBase64}`}
                  alt={`Captura de Minecraft: ${selected.filename}`}
                />
                <p>{selected.filename}</p>
              </>
            ) : (
              <div className="screenshot-placeholder">
                {opening ? <span className="spinner" /> : <Camera size={27} />}
                <span>{opening ? "Abriendo captura…" : "Selecciona una captura para previsualizarla."}</span>
              </div>
            )}
          </div>
        </div>
      )}
      <p className="news-source">Se muestran las 200 capturas PNG y JPEG más recientes de la carpeta de la instancia.</p>
    </section>
  );
}

function InstanceCoverPicker({
  coverId,
  previewUrl,
  coverAccent,
  disabled,
  onChange,
}: {
  coverId: string;
  previewUrl?: string;
  coverAccent?: string;
  disabled?: boolean;
  onChange: (coverId: string, imageBase64?: string, previewUrl?: string, coverAccent?: string) => void;
}) {
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const [error, setError] = useState<string | null>(null);

  async function importImage(event: ChangeEvent<HTMLInputElement>) {
    const file = event.currentTarget.files?.[0];
    event.currentTarget.value = "";
    if (!file) return;
    if (!["image/png", "image/jpeg", "image/webp"].includes(file.type)) {
      setError("Elige una imagen PNG, JPEG o WebP.");
      return;
    }
    if (file.size === 0 || file.size > 10 * 1024 * 1024) {
      setError("La imagen debe pesar como máximo 10 MB.");
      return;
    }
    try {
      const bitmap = await createImageBitmap(file);
      const canvas = document.createElement("canvas");
      canvas.width = 1;
      canvas.height = 1;
      const context = canvas.getContext("2d", { willReadFrequently: true });
      if (!context) {
        bitmap.close();
        throw new Error("No se pudo analizar el color de la imagen.");
      }
      context.drawImage(bitmap, 0, 0, 1, 1);
      const [red, green, blue] = context.getImageData(0, 0, 1, 1).data;
      bitmap.close();
      const accent = `#${[red, green, blue].map((channel) => channel.toString(16).padStart(2, "0")).join("")}`;
      const dataUrl = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => typeof reader.result === "string"
          ? resolve(reader.result)
          : reject(new Error("No se pudo leer la imagen seleccionada."));
        reader.onerror = () => reject(reader.error ?? new Error("No se pudo leer la imagen seleccionada."));
        reader.readAsDataURL(file);
      });
      const separator = dataUrl.indexOf(",");
      if (separator < 0) throw new Error("El formato de la imagen no es válido.");
      onChange("custom", dataUrl.slice(separator + 1), dataUrl, accent);
      setError(null);
    } catch (reason) {
      setError(errorMessage(reason));
    }
  }

  return (
    <div className="instance-cover-picker">
      <div className="instance-cover-options" role="group" aria-label="Portada de la instancia">
        {instanceCoverOptions.map((cover) => (
          <button
            className={coverId === cover.id ? "instance-cover-choice selected" : "instance-cover-choice"}
            type="button"
            key={cover.id}
            aria-pressed={coverId === cover.id}
            disabled={disabled}
            onClick={() => {
              onChange(cover.id);
              setError(null);
            }}
          >
            <span className={`instance-cover-preview cover-${cover.id}`} aria-hidden="true" />
            <span>{cover.name}</span>
          </button>
        ))}
        <button
          className={coverId === "custom" ? "instance-cover-choice selected" : "instance-cover-choice"}
          type="button"
          aria-pressed={coverId === "custom"}
          disabled={disabled}
          onClick={() => fileInputRef.current?.click()}
        >
          <span
            className="instance-cover-preview cover-custom"
            style={previewUrl ? {
              backgroundImage: `linear-gradient(180deg, #0002, #0008), url("${previewUrl}")`,
              "--cover-accent": coverAccent ?? undefined,
            } as InstanceCoverStyle : undefined}
            aria-hidden="true"
          >
            {!previewUrl && <Upload size={17} />}
          </span>
          <span>{previewUrl ? "Imagen propia" : "Elegir imagen"}</span>
        </button>
        <input
          ref={fileInputRef}
          className="sr-only"
          type="file"
          accept="image/png,image/jpeg,image/webp"
          onChange={(event) => void importImage(event)}
          disabled={disabled}
          aria-label="Elegir imagen de portada"
        />
      </div>
      <p className="instance-cover-hint">PNG, JPEG o WebP · hasta 10 MB</p>
      {error && <p className="error-message instance-cover-error" role="alert">{error}</p>}
    </div>
  );
}

function PreferencesView({
  accentColor,
  onAccentChange,
  mascotEnabled,
  onMascotChange,
}: {
  accentColor: string;
  onAccentChange: (color: string) => void;
  mascotEnabled: boolean;
  onMascotChange: (enabled: boolean) => void;
}) {
  return (
    <section className="utility-view" aria-labelledby="preferences-title">
      <div className="page-toolbar">
        <div><h1 id="preferences-title">Preferencias</h1><p>Ajustes globales de Aether Launcher.</p></div>
      </div>
      <div className="preferences-layout">
        <nav className="preferences-nav" aria-label="Secciones de preferencias">
          <a href="#preferences-appearance"><Palette size={16} /> Apariencia</a>
          <a href="#preferences-shortcuts"><Command size={16} /> Atajos</a>
        </nav>
        <div className="preferences-content">
          <div className="preferences-group" id="preferences-appearance">
      <section className="account-card preference-card" aria-labelledby="accent-title">
        <div className="section-heading">
          <div className="heading-icon"><Palette size={17} /></div>
          <div><h3 id="accent-title">Color de acento</h3><p>Se guarda en este dispositivo.</p></div>
        </div>
        <div className="accent-picker">
          <div className="accent-swatches" role="group" aria-label="Colores de acento predefinidos">
            {accentPresets.map((color) => (
              <button
                className={accentColor.toLowerCase() === color ? "accent-swatch selected" : "accent-swatch"}
                key={color}
                style={{ backgroundColor: color }}
                type="button"
                aria-label={`Usar acento ${color}`}
                aria-pressed={accentColor.toLowerCase() === color}
                onClick={() => onAccentChange(color)}
              />
            ))}
          </div>
          <label className="custom-accent">
            <span>Personalizado</span>
            <input
              type="color"
              value={accentColor}
              onChange={(event) => onAccentChange(event.target.value)}
              aria-label="Elegir color de acento personalizado"
            />
          </label>
          <button className="quiet-button" type="button" onClick={() => onAccentChange(defaultAccent)}>
            Restaurar
          </button>
        </div>
      </section>

      <section className="account-card preference-card" aria-labelledby="mascot-preference-title">
        <div className="section-heading">
          <div className="heading-icon"><Sparkles size={17} /></div>
          <div>
            <h3 id="mascot-preference-title">Mascota del launcher</h3>
            <p>Artemis pasea por la franja inferior y acompaña las descargas.</p>
          </div>
          <button
            className={mascotEnabled ? "preference-switch is-enabled" : "preference-switch"}
            type="button"
            role="switch"
            aria-checked={mascotEnabled}
            aria-label="Mostrar a Artemis"
            onClick={() => onMascotChange(!mascotEnabled)}
          >
            <span />
          </button>
        </div>
        <p className="preference-hint">
          {mascotEnabled
            ? "Si el sistema reduce el movimiento, Artemis permanece visible en reposo."
            : "Puedes volver a mostrarla desde esta preferencia."}
        </p>
      </section>
          </div>

          <div className="preferences-group" id="preferences-shortcuts">
      <section className="account-card preference-card" aria-labelledby="shortcuts-title">
        <div className="section-heading">
          <div className="heading-icon"><Command size={17} /></div>
          <div><h3 id="shortcuts-title">Atajos de teclado</h3><p>Usa Ctrl en Windows/Linux o ⌘ en macOS.</p></div>
        </div>
        <dl className="shortcut-list">
          <div><dt>Jugar</dt><dd><kbd>Ctrl</kbd> + <kbd>1</kbd></dd></div>
          <div><dt>Instancias</dt><dd><kbd>Ctrl</kbd> + <kbd>2</kbd></dd></div>
          <div><dt>Explorar</dt><dd><kbd>Ctrl</kbd> + <kbd>3</kbd></dd></div>
          <div><dt>Noticias</dt><dd><kbd>Ctrl</kbd> + <kbd>4</kbd></dd></div>
          <div><dt>Preferencias</dt><dd><kbd>Ctrl</kbd> + <kbd>5</kbd> <span>/</span> <kbd>Ctrl</kbd> + <kbd>,</kbd></dd></div>
          <div><dt>Instalar / jugar</dt><dd><kbd>Ctrl</kbd> + <kbd>Enter</kbd></dd></div>
        </dl>
      </section>
          </div>
        </div>
      </div>
    </section>
  );
}

function ProfileView({
  account,
  savedAccounts,
  sessionStatus,
  authError,
  switchingAccountId,
  onSwitchAccount,
  onRetryAccounts,
  onSignOut,
  onSignIn,
  onRefreshProfile,
  onSetActiveCape,
  onSetSkinModel,
  skinUploading,
  skinError,
  onUseSkin,
  signingIn,
  loading,
}: {
  account: Account | null;
  savedAccounts: Account[];
  sessionStatus: AccountSessionStatus;
  authError: string | null;
  switchingAccountId: string | null;
  onSwitchAccount: (uuid: string) => Promise<void>;
  onRetryAccounts: () => Promise<void>;
  onSignOut: () => Promise<void>;
  onSignIn: () => Promise<void>;
  onRefreshProfile: () => Promise<Account>;
  onSetActiveCape: (capeId: string | null) => Promise<Account>;
  onSetSkinModel: (variant: "classic" | "slim") => Promise<Account | null>;
  skinUploading: boolean;
  skinError: string | null;
  onUseSkin: (skin: SkinLibraryEntry, variant: "classic" | "slim") => Promise<Account | null>;
  signingIn: boolean;
  loading: boolean;
}) {
  const [profileTab, setProfileTab] = useState<"skins" | "capes" | "history">("skins");
  const [skinPageError, setSkinPageError] = useState<string | null>(null);
  const [openingSkinPage, setOpeningSkinPage] = useState(false);
  const [profileMoreOpen, setProfileMoreOpen] = useState(false);
  const [skinImportOpen, setSkinImportOpen] = useState(false);
  const [skinImportError, setSkinImportError] = useState<string | null>(null);
  const [accountPickerOpen, setAccountPickerOpen] = useState(false);
  const [copiedUuid, setCopiedUuid] = useState(false);
  const [copyError, setCopyError] = useState<string | null>(null);
  const [skinLibrary, setSkinLibrary] = useState<SkinLibraryEntry[]>([]);
  const [skinLibraryLoading, setSkinLibraryLoading] = useState(true);
  const [skinLibraryError, setSkinLibraryError] = useState<string | null>(null);
  const [skinLibraryNotice, setSkinLibraryNotice] = useState<string | null>(null);
  const [selectedSkinId, setSelectedSkinId] = useState<string | null>(null);
  const [skinHistoryIds, setSkinHistoryIds] = useState<string[]>([]);
  const [previewCapeId, setPreviewCapeId] = useState<string | null>(
    account?.capes.find((cape) => cape.state.toUpperCase() === "ACTIVE")?.id ?? null,
  );
  const [capeError, setCapeError] = useState<string | null>(null);
  const [capeNotice, setCapeNotice] = useState<string | null>(null);
  const [capeUpdating, setCapeUpdating] = useState(false);
  const [profileSyncing, setProfileSyncing] = useState(false);
  const [skinModel, setSkinModel] = useState<"classic" | "slim">("classic");
  const [skinName, setSkinName] = useState("");
  const [playerName, setPlayerName] = useState("");
  const [skinImporting, setSkinImporting] = useState<"file" | "player" | null>(null);
  const [renamingSkinId, setRenamingSkinId] = useState<string | null>(null);
  const [renameSkinName, setRenameSkinName] = useState("");
  const [confirmDeleteSkinId, setConfirmDeleteSkinId] = useState<string | null>(null);
  const skinFileInputRef = useRef<HTMLInputElement | null>(null);
  const profileMoreRef = useRef<HTMLDivElement | null>(null);
  const selectedSkin = skinLibrary.find((skin) => skin.id === selectedSkinId) ?? null;
  const activeCapeId = account?.capes.find((cape) => cape.state.toUpperCase() === "ACTIVE")?.id ?? null;
  const skinModelChanged = Boolean(account && skinModel !== (account.skinVariant ?? "classic"));
  const previewCapeUrl = account?.capes.find((cape) => cape.id === previewCapeId)?.url ?? null;
  const previewSkinUrl = selectedSkin
    ? `data:image/png;base64,${selectedSkin.dataBase64}`
    : account?.skinUrl ?? null;

  useEffect(() => {
    let mounted = true;
    setSkinLibraryLoading(true);
    setSkinLibraryError(null);
    invoke<SkinLibraryEntry[]>("list_skin_library", {
      activeTextureUrl: account?.skinUrl ?? null,
    })
      .then((skins) => {
        if (mounted) {
          setSkinLibrary(skins);
          setSelectedSkinId(skins.find((skin) => skin.active)?.id ?? null);
        }
      })
      .catch((reason: unknown) => {
        if (mounted) setSkinLibraryError(errorMessage(reason));
      })
      .finally(() => {
        if (mounted) setSkinLibraryLoading(false);
      });
    setSelectedSkinId(null);
    setSkinModel(account?.skinVariant ?? "classic");
    return () => {
      mounted = false;
    };
  }, [account?.uuid, account?.skinUrl, account?.skinVariant]);

  useEffect(() => {
    setPreviewCapeId(account?.capes.find((cape) => cape.state.toUpperCase() === "ACTIVE")?.id ?? null);
    if (!account) {
      setSkinHistoryIds([]);
      return;
    }
    try {
      const saved = window.localStorage.getItem(`aether.skin-history.${account.uuid}`);
      const parsed: unknown = saved ? JSON.parse(saved) : [];
      setSkinHistoryIds(Array.isArray(parsed) ? parsed.filter((id): id is string => typeof id === "string") : []);
    } catch (reason) {
      setSkinLibraryError(`No se pudo cargar el historial local: ${errorMessage(reason)}`);
      setSkinHistoryIds([]);
    }
  }, [account?.uuid, account?.capes]);

  useEffect(() => {
    if (!profileMoreOpen) return;
    function closeOnOutsideClick(event: PointerEvent) {
      if (event.target instanceof Node && !profileMoreRef.current?.contains(event.target)) {
        setProfileMoreOpen(false);
      }
    }
    function closeOnEscape(event: KeyboardEvent) {
      if (event.key === "Escape") setProfileMoreOpen(false);
    }
    document.addEventListener("pointerdown", closeOnOutsideClick);
    document.addEventListener("keydown", closeOnEscape);
    return () => {
      document.removeEventListener("pointerdown", closeOnOutsideClick);
      document.removeEventListener("keydown", closeOnEscape);
    };
  }, [profileMoreOpen]);

  async function openSkinManager() {
    setOpeningSkinPage(true);
    setSkinPageError(null);
    try {
      await invoke("open_skin_management");
    } catch (reason) {
      setSkinPageError(errorMessage(reason));
    } finally {
      setOpeningSkinPage(false);
    }
  }

  async function copyUuid() {
    if (!account) return;
    setCopyError(null);
    try {
      await navigator.clipboard.writeText(account.uuid);
      setCopiedUuid(true);
      window.setTimeout(() => setCopiedUuid(false), 1800);
    } catch {
      setCopyError("No se pudo copiar el UUID. Comprueba los permisos del portapapeles.");
    }
  }

  function openSkinImport() {
    setSkinImportError(null);
    setSkinLibraryError(null);
    setSkinImportOpen(true);
  }

  async function importPngFile(file: File | undefined) {
    setSkinImportError(null);
    setSkinLibraryNotice(null);
    setSkinLibraryError(null);
    if (!file) return;
    const isPng = file.type === "image/png" || /\.png$/i.test(file.name);
    if (!isPng || file.size > 1024 * 1024) {
      setSkinImportError(!isPng
        ? "Elige una imagen PNG."
        : "La skin debe pesar como máximo 1 MB.");
      if (skinFileInputRef.current) skinFileInputRef.current.value = "";
      return;
    }

    let bitmap: ImageBitmap;
    try {
      bitmap = await createImageBitmap(file);
    } catch {
      setSkinImportError("El archivo seleccionado no es un PNG válido.");
      if (skinFileInputRef.current) skinFileInputRef.current.value = "";
      return;
    }
    const width = bitmap.width;
    const height = bitmap.height;
    bitmap.close();
    if (width !== 64 || (height !== 64 && height !== 32)) {
      setSkinImportError("La skin debe medir 64 × 64 o 64 × 32 píxeles (formato heredado).");
      if (skinFileInputRef.current) skinFileInputRef.current.value = "";
      return;
    }

    setSkinImporting("file");
    try {
      const dataUrl = await new Promise<string>((resolve, reject) => {
        const reader = new FileReader();
        reader.onload = () => typeof reader.result === "string"
          ? resolve(reader.result)
          : reject(new Error("No se pudo leer el PNG seleccionado."));
        reader.onerror = () => reject(new Error("No se pudo leer el PNG seleccionado."));
        reader.readAsDataURL(file);
      });
      await saveSkinToLibrary(
        skinName.trim() || file.name.replace(/\.png$/i, ""),
        dataUrl.slice(dataUrl.indexOf(",") + 1),
        width,
        height,
      );
      if (height === 32) setSkinModel("classic");
      setSkinName("");
      setSkinImportError(null);
      setSkinImportOpen(false);
      if (height === 32) {
        setSkinLibraryNotice("Skin heredada añadida. Algunos diseños antiguos pueden verse distintos al aplicarlos.");
      }
    } catch (reason) {
      setSkinImportError(errorMessage(reason));
    } finally {
      setSkinImporting(null);
      if (skinFileInputRef.current) skinFileInputRef.current.value = "";
    }
  }

  async function saveSkinToLibrary(name: string, imageBase64: string, width?: number, height?: number) {
    const saved = await invoke<SkinLibraryEntry>("save_skin_to_library", { name, imageBase64 });
    setSkinLibrary((current) => [saved, ...current]);
    setSelectedSkinId(saved.id);
    if (width && height) {
      setSkinLibraryNotice(`Skin añadida a la biblioteca · ${width} × ${height}.`);
    }
  }

  async function importPlayerSkin() {
    const username = playerName.trim();
    if (!username) {
      setSkinImportError("Escribe el nombre de Minecraft Java del jugador.");
      return;
    }
    setSkinImporting("player");
    setSkinImportError(null);
    setSkinLibraryError(null);
    setSkinLibraryNotice(null);
    try {
      const saved = await invoke<SkinLibraryEntry>("import_skin_from_username", {
        name: skinName.trim() || `Skin de ${username}`,
        username,
      });
      setSkinLibrary((current) => [saved, ...current]);
      setSelectedSkinId(saved.id);
      setPlayerName("");
      setSkinName("");
      setSkinImportError(null);
      setSkinImportOpen(false);
      setSkinLibraryNotice(`Skin de ${username} añadida a la biblioteca.`);
    } catch (reason) {
      setSkinImportError(errorMessage(reason));
    } finally {
      setSkinImporting(null);
    }
  }

  async function openNameMcSearch() {
    const username = playerName.trim();
    if (!username) return;
    setSkinImportError(null);
    try {
      await invoke("open_namemc_search", { username });
    } catch (reason) {
      setSkinImportError(errorMessage(reason));
    }
  }

  async function renameLibrarySkin(skin: SkinLibraryEntry) {
    const name = renameSkinName.trim();
    if (!name) {
      setSkinLibraryError("Escribe un nombre para la skin.");
      return;
    }
    setSkinLibraryError(null);
    try {
      await invoke("rename_skin_in_library", { skinId: skin.id, name });
      setSkinLibrary((current) => current.map((entry) =>
        entry.id === skin.id ? { ...entry, name } : entry,
      ));
      setRenamingSkinId(null);
      setSkinLibraryNotice(`Skin renombrada a «${name}».`);
    } catch (reason) {
      setSkinLibraryError(errorMessage(reason));
    }
  }

  async function deleteLibrarySkin(skin: SkinLibraryEntry) {
    setSkinLibraryError(null);
    try {
      await invoke("delete_skin_from_library", { skinId: skin.id });
      setSkinLibrary((current) => current.filter((entry) => entry.id !== skin.id));
      if (selectedSkinId === skin.id) setSelectedSkinId(null);
      setConfirmDeleteSkinId(null);
      setSkinLibraryNotice(`«${skin.name}» se eliminó de la biblioteca.`);
    } catch (reason) {
      setSkinLibraryError(errorMessage(reason));
    }
  }

  async function useLibrarySkin(skin: SkinLibraryEntry): Promise<boolean> {
    setSkinLibraryError(null);
    setSkinLibraryNotice(null);
    if (!account) {
      setSkinLibraryError("Conecta una cuenta Microsoft para subir una skin.");
      return false;
    }
    const updatedAccount = await onUseSkin(skin, skinModel);
    if (!updatedAccount) return false;
    setSelectedSkinId(skin.id);
    const nextHistory = [skin.id, ...skinHistoryIds.filter((id) => id !== skin.id)].slice(0, 12);
    setSkinHistoryIds(nextHistory);
    try {
      window.localStorage.setItem(`aether.skin-history.${updatedAccount.uuid}`, JSON.stringify(nextHistory));
    } catch (reason) {
      setSkinLibraryError(`La skin se aplicó, pero no se pudo guardar el historial local: ${errorMessage(reason)}`);
    }
    setSkinLibraryNotice(`«${skin.name}» se aplicó a la cuenta ${updatedAccount.username}.`);
    try {
      const entries = await invoke<SkinLibraryEntry[]>("list_skin_library", {
        activeTextureUrl: updatedAccount.skinUrl,
      });
      setSkinLibrary(entries);
    } catch (reason) {
      setSkinLibraryError(errorMessage(reason));
    }
    return true;
  }

  async function synchronizeProfile() {
    setProfileSyncing(true);
    setCapeError(null);
    setCapeNotice(null);
    try {
      const updated = await onRefreshProfile();
      setPreviewCapeId(updated.capes.find((cape) => cape.state.toUpperCase() === "ACTIVE")?.id ?? null);
      setCapeNotice("Perfil sincronizado con Minecraft Services.");
    } catch (reason) {
      setCapeError(errorMessage(reason));
    } finally {
      setProfileSyncing(false);
    }
  }

  async function applyProfileChanges() {
    if (!account) return;
    setCapeError(null);
    setCapeNotice(null);
    setSkinLibraryNotice(null);
    if (selectedSkin) {
      if (!(await useLibrarySkin(selectedSkin))) return;
    } else if (skinModelChanged) {
      const updated = await onSetSkinModel(skinModel);
      if (!updated) return;
      setSkinLibraryNotice(`El modelo ${skinModel === "slim" ? "Slim" : "Classic"} se aplicó a tu skin actual.`);
    }
    if (previewCapeId !== activeCapeId) {
      setCapeUpdating(true);
      try {
        await onSetActiveCape(previewCapeId);
        setCapeNotice(previewCapeId ? "La capa se activó en tu cuenta." : "Se quitó la capa activa de tu cuenta.");
      } catch (reason) {
        setCapeError(errorMessage(reason));
      } finally {
        setCapeUpdating(false);
      }
    }
  }

  const sessionLabel = loading || sessionStatus === "checking"
    ? "Comprobando sesión"
    : sessionStatus === "active"
      ? "Sesión activa"
      : sessionStatus === "error"
        ? "Sesión no disponible"
        : "Sin sesión activa";

  return (
    <section className="utility-view profile-view" aria-labelledby="profile-title">
      <div className="page-toolbar profile-toolbar">
        <div><h1 id="profile-title">Perfil</h1><p>Cuenta y apariencia de Minecraft Java.</p></div>
        <div className="profile-more-menu" ref={profileMoreRef}>
          <button className="icon-button" type="button" onClick={() => setProfileMoreOpen((open) => !open)} aria-expanded={profileMoreOpen} aria-label="Más opciones de perfil" title="Más opciones">
            <MoreHorizontal size={18} />
          </button>
          {profileMoreOpen && (
            <div className="profile-more-options" role="menu">
              <button type="button" role="menuitem" onClick={() => { setProfileMoreOpen(false); void openSkinManager(); }} disabled={openingSkinPage}>
                {openingSkinPage ? <span className="spinner" /> : <ExternalLink size={14} />} Perfil oficial de Minecraft
              </button>
            </div>
          )}
        </div>
      </div>
      <section className="account-card preference-card profile-card" aria-labelledby="profile-account-title">
        <div className="section-heading">
          <div className="heading-icon"><UserRound size={17} /></div>
          <div>
            <h3 id="profile-account-title">Cuenta de Minecraft</h3>
            <p>Elige la cuenta que se usará al iniciar tus partidas.</p>
          </div>
        </div>
        <div className="profile-account-panel">
          <div className="profile-account-heading">
            <span className="profile-account-avatar">
              {account
                ? <SkinHead skinUrl={account.skinUrl} alt={`Cabeza de ${account.username}`} />
                : <UserRound size={22} aria-hidden="true" />}
            </span>
            <div className="profile-account-name">
              <strong>{account?.username ?? (loading ? "Comprobando cuenta…" : "Ninguna cuenta seleccionada")}</strong>
              <span>{account ? "Minecraft Java Edition" : "Inicia sesión o elige una cuenta guardada."}</span>
            </div>
            <span className={`profile-session-badge ${sessionStatus === "active" ? "is-active" : sessionStatus === "error" ? "is-error" : ""}`}>
              <span />{sessionLabel}
            </span>
          </div>
          {account && (
            <div className="profile-account-uuid">
              <span>UUID</span>
              <code className="selectable-text">{account.uuid}</code>
              <button className="icon-button" type="button" onClick={() => void copyUuid()} aria-label="Copiar UUID" title="Copiar UUID">
                <Copy size={14} />
              </button>
              {copiedUuid && <small role="status">Copiado</small>}
            </div>
          )}
          <div className="profile-account-actions">
            {(savedAccounts.length > 1 || (!account && savedAccounts.length > 0)) && (
              <button
                className="secondary-button"
                type="button"
                onClick={() => setAccountPickerOpen((open) => !open)}
                aria-expanded={accountPickerOpen}
                aria-controls="saved-account-picker"
                disabled={loading || signingIn || switchingAccountId !== null}
              >
                <RefreshCw size={14} />{account ? "Cambiar cuenta" : "Elegir cuenta guardada"}
              </button>
            )}
            <button className="create-instance-button" type="button" onClick={() => void onSignIn()} disabled={signingIn || loading}>
              {signingIn ? <span className="spinner" /> : <span className="microsoft-mark" aria-hidden="true"><i /><i /><i /><i /></span>}
              {signingIn ? "Esperando a Microsoft…" : account || savedAccounts.length ? "Añadir otra cuenta" : "Conectar cuenta Microsoft"}
              {!signingIn && <ArrowUpRight size={15} />}
            </button>
            {account && (
              <button className="secondary-button profile-signout-button" type="button" onClick={() => void onSignOut()} disabled={signingIn || switchingAccountId !== null}>
                <LogOut size={14} /> Cerrar sesión
              </button>
            )}
          </div>
          {accountPickerOpen && savedAccounts.length > 0 && (
            <div className="profile-account-picker" id="saved-account-picker" aria-label="Cuentas guardadas">
              {savedAccounts.map((savedAccount) => {
                const selected = savedAccount.uuid === account?.uuid;
                const switching = switchingAccountId === savedAccount.uuid;
                return (
                  <button
                    className={selected ? "profile-account-option selected" : "profile-account-option"}
                    type="button"
                    key={savedAccount.uuid}
                    onClick={() => void onSwitchAccount(savedAccount.uuid)}
                    disabled={selected || signingIn || switchingAccountId !== null}
                    aria-current={selected ? "true" : undefined}
                  >
                    <span className="profile-account-option-avatar"><SkinHead skinUrl={savedAccount.skinUrl} alt="" /></span>
                    <span><strong>{savedAccount.username}</strong><small>{selected ? "Cuenta actual" : "Cuenta guardada"}</small></span>
                    {switching ? <span className="spinner" /> : selected ? <ShieldCheck size={15} /> : null}
                  </button>
                );
              })}
            </div>
          )}
          {authError && (
            <div className="profile-auth-error" role="alert">
              <p>{authError}</p>
              <button className="secondary-button" type="button" onClick={() => void onRetryAccounts()} disabled={loading || switchingAccountId !== null}>
                <RefreshCw size={13} /> Reintentar
              </button>
            </div>
          )}
          {copyError && <p className="error-message profile-copy-error" role="alert">{copyError}</p>}
        </div>
      </section>
      <section className="account-card preference-card profile-card profile-appearance-card" aria-labelledby="profile-appearance-title">
        <div className="section-heading">
          <div className="heading-icon"><UserRound size={17} /></div>
          <div>
            <h3 id="profile-appearance-title">Apariencia del jugador</h3>
            <p>Previsualiza tus cambios antes de aplicarlos.</p>
          </div>
        </div>
        {skinPageError && <p className="error-message profile-copy-error" role="alert">{skinPageError}</p>}
        <div className="skin-management profile-workspace">
          <aside className="profile-preview-column">
          <div className="profile-skin-model-picker">
            <div>
              <strong>Modelo de jugador</strong>
              <span>Elige la forma de brazos que se usará al aplicar.</span>
            </div>
            <div className="profile-skin-model-options" role="group" aria-label="Modelo de jugador para la skin">
              <button
                type="button"
                className={skinModel === "classic" ? "profile-skin-model selected" : "profile-skin-model"}
                aria-pressed={skinModel === "classic"}
                onClick={() => setSkinModel("classic")}
              >
                <SkinModelIcon model="classic" />
                <span><strong>Classic</strong><small>Brazos anchos</small></span>
                {skinModel === "classic" && <Check size={15} />}
              </button>
              <button
                type="button"
                className={skinModel === "slim" ? "profile-skin-model selected" : "profile-skin-model"}
                aria-pressed={skinModel === "slim"}
                onClick={() => setSkinModel("slim")}
              >
                <SkinModelIcon model="slim" />
                <span><strong>Slim</strong><small>Brazos finos</small></span>
                {skinModel === "slim" && <Check size={15} />}
              </button>
            </div>
          </div>

          {(account || selectedSkin) && (
            <Suspense fallback={<div className="profile-preview-loading"><span className="spinner" /> Preparando vista 3D…</div>}>
              <SkinPreview3D
                skinUrl={previewSkinUrl}
                capeUrl={previewCapeUrl}
                model={skinModel}
              />
            </Suspense>
          )}
          <button
            className="create-instance-button profile-apply-button"
            type="button"
            onClick={() => void applyProfileChanges()}
            disabled={!account || (!selectedSkin && !skinModelChanged && previewCapeId === activeCapeId) || skinUploading || capeUpdating || profileSyncing || skinImporting !== null}
          >
            {skinUploading || capeUpdating ? <span className="spinner" /> : <Check size={15} />} Aplicar cambios
          </button>
          <p className="profile-preview-note">Vista previa: nada se aplica a tu cuenta hasta que pulses este botón.</p>
          {skinError && (
            <div className="profile-skin-recovery">
              <p className="profile-skin-message error" role="alert">{skinError}</p>
              <div>
                {account && selectedSkin && <button className="secondary-button" type="button" onClick={() => void useLibrarySkin(selectedSkin)} disabled={skinUploading || signingIn}><RefreshCw size={13} /> Reintentar</button>}
                <button className="secondary-button" type="button" onClick={() => void onSignIn()} disabled={signingIn || loading}>{signingIn ? <span className="spinner" /> : <RefreshCw size={13} />} Volver a iniciar sesión</button>
              </div>
            </div>
          )}
          </aside>

          <div className="profile-panel-column">
            <nav className="profile-tabs" role="tablist" aria-label="Gestión de apariencia">
              <button className={profileTab === "skins" ? "active" : ""} type="button" role="tab" aria-selected={profileTab === "skins"} onClick={() => setProfileTab("skins")}>
                <Palette size={15} /> Skins <span>{skinLibrary.length}</span>
              </button>
              <button className={profileTab === "capes" ? "active" : ""} type="button" role="tab" aria-selected={profileTab === "capes"} onClick={() => setProfileTab("capes")}>
                <Sparkles size={15} /> Capas <span>{account?.capes.length ?? 0}</span>
              </button>
              <button className={profileTab === "history" ? "active" : ""} type="button" role="tab" aria-selected={profileTab === "history"} onClick={() => setProfileTab("history")}>
                <Clock3 size={15} /> Historial
              </button>
            </nav>
            {profileTab === "skins" && (
              <>

          <section className="profile-skin-library" aria-labelledby="skin-library-title">
            <div className="profile-skin-library-heading">
              <div>
                <h4 id="skin-library-title">Mi biblioteca</h4>
                <p>Las skins se guardan localmente en este dispositivo.</p>
              </div>
              <div className="profile-library-actions">
                <span>{skinLibrary.length} {skinLibrary.length === 1 ? "skin" : "skins"}</span>
              </div>
            </div>
            {skinLibraryError && <p className="profile-skin-message error" role="alert">{skinLibraryError}</p>}
            {skinLibraryNotice && <p className="profile-skin-message success" role="status">{skinLibraryNotice}</p>}
            {skinLibraryLoading ? (
              <div className="profile-skin-library-loading"><span className="spinner" /> Cargando biblioteca…</div>
            ) : skinLibrary.length === 0 ? (
              <div className="profile-skin-empty">
                <div className="heading-icon"><Palette size={17} /></div>
                <strong>Aún no tienes skins guardadas</strong>
                <span>Importa una imagen PNG o busca un jugador.</span>
                <button className="secondary-button" type="button" onClick={openSkinImport}>
                  <Plus size={14} /> Añadir skin
                </button>
              </div>
            ) : (
              <div className="profile-skin-grid">
                <button className="profile-skin-add-card" type="button" onClick={openSkinImport}>
                  <span><Plus size={19} /></span><strong>Añadir skin</strong><small>PNG o jugador</small>
                </button>
                {skinLibrary.map((skin) => (
                  <article
                    className={`profile-skin-card${selectedSkinId === skin.id ? " selected" : ""}`}
                    key={skin.id}
                  >
                    <button
                      type="button"
                      className="profile-skin-preview-button"
                      onClick={() => {
                        setSelectedSkinId(skin.id);
                        if (skin.height === 32) setSkinModel("classic");
                      }}
                      aria-pressed={selectedSkinId === skin.id}
                      aria-label={`Previsualizar ${skin.name}`}
                    >
                      <span className="profile-skin-avatar">
                        <SkinHead skinUrl={`data:image/png;base64,${skin.dataBase64}`} alt={`Cabeza de ${skin.name}`} />
                      </span>
                      <span className="profile-skin-card-copy">
                        <strong>{skin.name}</strong>
                        <small>{skin.width} × {skin.height}{skin.height === 32 ? " · heredada" : ""}</small>
                      </span>
                      {skin.active && <span className="profile-skin-active-badge"><Check size={11} /> ACTIVA</span>}
                    </button>
                    {renamingSkinId === skin.id ? (
                      <div className="profile-skin-rename">
                        <input
                          aria-label={`Nuevo nombre para ${skin.name}`}
                          value={renameSkinName}
                          maxLength={40}
                          onChange={(event) => setRenameSkinName(event.target.value)}
                          onKeyDown={(event) => {
                            if (event.key === "Enter") void renameLibrarySkin(skin);
                            if (event.key === "Escape") setRenamingSkinId(null);
                          }}
                        />
                        <button className="icon-button" type="button" onClick={() => void renameLibrarySkin(skin)} aria-label="Guardar nombre">
                          <Check size={14} />
                        </button>
                        <button className="icon-button" type="button" onClick={() => setRenamingSkinId(null)} aria-label="Cancelar cambio de nombre">
                          <ChevronDown size={14} />
                        </button>
                      </div>
                    ) : confirmDeleteSkinId === skin.id ? (
                      <div className="profile-skin-delete-confirm">
                        <span>¿Quitar de la biblioteca?</span>
                        <button className="quiet-button" type="button" onClick={() => setConfirmDeleteSkinId(null)}>Cancelar</button>
                        <button className="danger-button" type="button" onClick={() => void deleteLibrarySkin(skin)}>Eliminar</button>
                      </div>
                    ) : (
                      <div className="profile-skin-card-actions">
                        <button
                          className="profile-skin-use-button"
                          type="button"
                          onClick={() => {
                            setSelectedSkinId(skin.id);
                            if (skin.height === 32) setSkinModel("classic");
                          }}
                          disabled={selectedSkinId === skin.id}
                          title={selectedSkinId === skin.id ? "Esta skin está en la vista previa" : "Previsualizar esta skin"}
                        >
                          {selectedSkinId === skin.id ? <Check size={13} /> : <UserRound size={13} />}
                          {selectedSkinId === skin.id ? "Seleccionada" : "Previsualizar"}
                        </button>
                        <button
                          className="icon-button"
                          type="button"
                          onClick={() => {
                            setRenamingSkinId(skin.id);
                            setRenameSkinName(skin.name);
                          }}
                          aria-label={`Renombrar ${skin.name}`}
                          title="Renombrar"
                        >
                          <Pencil size={13} />
                        </button>
                        <button
                          className="icon-button profile-skin-remove"
                          type="button"
                          onClick={() => setConfirmDeleteSkinId(skin.id)}
                          aria-label={`Eliminar ${skin.name} de la biblioteca`}
                          title="Eliminar de la biblioteca"
                        >
                          <Trash2 size={13} />
                        </button>
                      </div>
                    )}
                  </article>
                ))}
              </div>
            )}
          </section>

          {skinImportOpen && (
            <div className="confirm-overlay" onMouseDown={(event) => {
              if (event.target === event.currentTarget && skinImporting === null) {
                setSkinImportError(null);
                setSkinImportOpen(false);
              }
            }}>
              <section className="profile-skin-import-modal" role="dialog" aria-modal="true" aria-labelledby="skin-import-title">
                <div className="profile-skin-import-modal-heading">
                  <div><h3 id="skin-import-title">Añadir una skin</h3><p>Importa una textura. No hay herramientas de dibujo.</p></div>
                  <button className="icon-button" type="button" onClick={() => { setSkinImportError(null); setSkinImportOpen(false); }} disabled={skinImporting !== null} aria-label="Cerrar">
                    <X size={16} />
                  </button>
                </div>
                {skinImportError && <p className="profile-skin-message error" role="alert">{skinImportError}</p>}
          <section className="profile-skin-import">
            <div className="profile-skin-library-heading">
              <div>
                <h4>Fuente de la skin</h4>
                <p>64 × 64 o 64 × 32 heredado · PNG de hasta 1 MB.</p>
              </div>
            </div>
            <label className="profile-skin-name-field">
              <span>Nombre en la biblioteca <small>(opcional)</small></span>
              <input
                value={skinName}
                maxLength={40}
                onChange={(event) => setSkinName(event.target.value)}
                placeholder="Ej. Explorador del bosque"
                disabled={skinImporting !== null}
              />
            </label>
            <div className="profile-skin-import-grid">
              <div className="profile-skin-import-option">
                <div><strong>Desde un archivo PNG</strong><span>64 × 64 o 64 × 32 heredado · máximo 1 MB</span></div>
                <input
                  ref={skinFileInputRef}
                  className="profile-skin-file-input"
                  type="file"
                  accept="image/png,.png"
                  onChange={(event) => void importPngFile(event.target.files?.[0])}
                />
                <button className="secondary-button" type="button" onClick={() => skinFileInputRef.current?.click()} disabled={skinImporting !== null}>
                  {skinImporting === "file" ? <span className="spinner" /> : <Plus size={14} />}
                  Elegir PNG
                </button>
              </div>
              <form
                className="profile-skin-import-option"
                onSubmit={(event) => {
                  event.preventDefault();
                  void importPlayerSkin();
                }}
              >
                <label htmlFor="skin-player-name"><strong>Desde un jugador</strong><span>Busca su skin pública de Minecraft Java.</span></label>
                <div className="profile-skin-import-control">
                  <input
                    id="skin-player-name"
                    value={playerName}
                    maxLength={16}
                    onChange={(event) => setPlayerName(event.target.value)}
                    placeholder="Nombre de jugador"
                    disabled={skinImporting !== null}
                  />
                  <button className="secondary-button" type="submit" disabled={skinImporting !== null}>
                    {skinImporting === "player" ? <span className="spinner" /> : <Plus size={14} />}
                    Buscar
                  </button>
                </div>
                <div className="profile-skin-player-links">
                  <span>La importación consulta el perfil público de Minecraft.</span>
                  <button className="quiet-button name-mc-link" type="button" onClick={() => void openNameMcSearch()} disabled={!playerName.trim() || skinImporting !== null}>
                    <ExternalLink size={13} /> Abrir este nick en NameMC
                  </button>
                </div>
              </form>
            </div>
            {!account && <p className="profile-skin-login-hint">Puedes guardar y previsualizar skins sin iniciar sesión; para aplicarlas, conecta una cuenta Microsoft.</p>}
          </section>
              </section>
            </div>
          )}
              </>
            )}
            {profileTab === "capes" && (
              <section className="profile-capes-panel" aria-labelledby="profile-capes-title">
                <div className="profile-skin-library-heading">
                  <div><h4 id="profile-capes-title">Capas de tu cuenta</h4><p>Elige una capa que ya poseas o sincroniza tu perfil.</p></div>
                  <div className="profile-cape-heading-actions">
                    <span>{account?.capes.length ?? 0} {account?.capes.length === 1 ? "capa" : "capas"}</span>
                    <button className="quiet-button" type="button" onClick={() => void synchronizeProfile()} disabled={!account || profileSyncing || capeUpdating}>
                      {profileSyncing ? <span className="spinner" /> : <RefreshCw size={13} />} Sincronizar
                    </button>
                  </div>
                </div>
                {capeError && (
                  <div className="profile-cape-feedback error" role="alert">
                    <span>{capeError}</span>
                    <button className="secondary-button" type="button" onClick={() => void synchronizeProfile()} disabled={profileSyncing}>
                      <RefreshCw size={13} /> Reintentar
                    </button>
                    <button className="secondary-button" type="button" onClick={() => void onSignIn()} disabled={signingIn || loading}>
                      Volver a iniciar sesión
                    </button>
                  </div>
                )}
                {capeNotice && <p className="profile-cape-feedback success" role="status">{capeNotice}</p>}
                {account?.capes.length ? (
                  <>
                    <div className="profile-cape-grid">
                      <button className={previewCapeId === null ? "profile-cape-card selected" : "profile-cape-card"} type="button" onClick={() => setPreviewCapeId(null)} aria-pressed={previewCapeId === null}>
                        <span className="profile-cape-art no-cape"><X size={22} /></span>
                        <strong>Sin capa</strong>
                        {activeCapeId === null && <small>ACTIVA</small>}
                      </button>
                      {account.capes.map((cape) => (
                        <button className={previewCapeId === cape.id ? "profile-cape-card selected" : "profile-cape-card"} type="button" key={cape.id} onClick={() => setPreviewCapeId(cape.id)} aria-pressed={previewCapeId === cape.id}>
                          <span className="profile-cape-art"><CapeTexturePreview url={cape.url} name={cape.alias || "Minecraft"} /></span>
                          <strong>{cape.alias || "Capa de Minecraft"}</strong>
                          {cape.state.toUpperCase() === "ACTIVE" && <small>ACTIVA</small>}
                        </button>
                      ))}
                    </div>
                    <p className="profile-cape-note">La selección se aplica a la cuenta al pulsar «Aplicar cambios». Solo aparecen capas que ya posees.</p>
                  </>
                ) : (
                  <div className="profile-cape-empty">
                    <div className="heading-icon"><Sparkles size={17} /></div>
                    <strong>{account ? "Esta cuenta no tiene capas" : "Conecta una cuenta para consultar las capas"}</strong>
                    <span>{account
                      ? "Si tu cuenta obtiene una capa más adelante, aparecerá aquí al sincronizar el perfil."
                      : "Las capas se cargarán desde Minecraft Services al iniciar sesión."}</span>
                  </div>
                )}
              </section>
            )}
            {profileTab === "history" && (
              <section className="profile-skin-library" aria-labelledby="profile-history-title">
                <div className="profile-skin-library-heading">
                  <div><h4 id="profile-history-title">Skins recientes</h4><p>Historial local de las skins que aplicaste desde este launcher.</p></div>
                  <span>{skinHistoryIds.length} recientes</span>
                </div>
                {skinHistoryIds.length ? (
                  <div className="profile-history-list">
                    {skinHistoryIds.map((id) => {
                      const skin = skinLibrary.find((entry) => entry.id === id);
                      if (!skin) return null;
                      return (
                        <article className="profile-history-item" key={skin.id}>
                          <span className="profile-skin-avatar"><SkinHead skinUrl={`data:image/png;base64,${skin.dataBase64}`} alt="" /></span>
                          <span><strong>{skin.name}</strong><small>{skin.width} × {skin.height}</small></span>
                          <button className="secondary-button" type="button" onClick={() => { setSelectedSkinId(skin.id); setProfileTab("skins"); }}>
                            <RefreshCw size={13} /> Volver a usar
                          </button>
                        </article>
                      );
                    })}
                  </div>
                ) : (
                  <div className="profile-cape-empty">
                    <div className="heading-icon"><Clock3 size={17} /></div>
                    <strong>Aún no hay skins en el historial</strong>
                    <span>Las skins que apliques aparecerán aquí para volver a previsualizarlas.</span>
                  </div>
                )}
              </section>
            )}
          </div>
        </div>
      </section>
    </section>
  );
}

function ModsView({
  instance,
  logs,
  logsRequest,
  onOpenInstances,

  onDeleteInstance,
  account,
  versions,
  versionsLoading,
  saving,
  installed,
  launching,
  running,
  onLaunch,
  onInstall,
  onOpenFolder,
  onSaveInstance,
  error,
  onError,
  onClearError,
  onInstanceUpdated,
  installing,
  progress,
  onLoaderInstallState,
  openCatalogForInstance,
  onCatalogOpened,
}: {
  instance: GameInstance | null;
  logs: string[];
  logsRequest: {
    id: number;
    instanceId: string;
    target: InstanceDetailTarget;
  } | null;
  onOpenInstances: () => void;

  onDeleteInstance: (instance: GameInstance) => Promise<void>;
  account: Account | null;
  versions: GameVersion[];
  versionsLoading: boolean;
  saving: boolean;
  installed: boolean;
  launching: boolean;
  running: boolean;
  onLaunch: () => Promise<void>;
  onInstall: () => Promise<void>;
  onOpenFolder: (instanceId: string) => Promise<void>;
  onSaveInstance: (form: InstanceForm) => Promise<GameInstance>;
  error: string | null;
  onError: (message: string | null) => void;
  onClearError: () => void;
  onInstanceUpdated: (instance: GameInstance) => void;
  installing: boolean;
  progress: InstallProgress | null;
  onLoaderInstallState: (installing: boolean) => void;
  openCatalogForInstance: {
    instanceId: string;
    loader: InstanceLoader;
    projectType: CatalogProjectType;
    source: "modrinth" | "curseforge";
  } | null;
  onCatalogOpened: (instanceId: string) => void;
}) {
  const [source, setSource] = useState<"modrinth" | "curseforge">("modrinth");
  const [projectType, setProjectType] = useState<CatalogProjectType>("mod");
  const [query, setQuery] = useState("");
  const [submittedQuery, setSubmittedQuery] = useState("");
  const [searchRequest, setSearchRequest] = useState(0);
  const [loader, setLoader] = useState(instance?.loader ?? "vanilla");
  const [results, setResults] = useState<ModSearchResult[]>([]);
  const [mods, setMods] = useState<InstalledMod[]>([]);
  const [resourcePacks, setResourcePacks] = useState<InstalledResourcePack[]>([]);
  const [installedProjectIds, setInstalledProjectIds] = useState<Set<string>>(() => new Set());
  const [loaderVersions, setLoaderVersions] = useState<LoaderVersion[]>([]);
  const [selectedLoaderVersion, setSelectedLoaderVersion] = useState("");
  const [curseForgeKeyRequired, setCurseForgeKeyRequired] = useState(false);
  const [busy, setBusy] = useState(false);
  const [searched, setSearched] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const [detailTab, setDetailTab] = useState<"summary" | "mods" | "screenshots" | "settings" | "logs">("summary");
  const [settingsSection, setSettingsSection] = useState<"general" | "java" | "loader" | "advanced">("general");
  const [catalogOpen, setCatalogOpen] = useState(false);
  const [pendingModRemoval, setPendingModRemoval] = useState<string | null>(null);
  const [pendingResourcePackRemoval, setPendingResourcePackRemoval] = useState<string | null>(null);
  const [pendingModVersion, setPendingModVersion] = useState<ModSearchResult | null>(null);
  const [availableModVersions, setAvailableModVersions] = useState<ModVersion[]>([]);
  const [selectedModVersion, setSelectedModVersion] = useState("");
  const [loadingModVersions, setLoadingModVersions] = useState(false);
  const [pendingInstanceDelete, setPendingInstanceDelete] = useState(false);
  const [pendingLoaderChange, setPendingLoaderChange] = useState(false);
  const [lastSessionAt, setLastSessionAt] = useState<number | null>(null);
  const [pathCopyMessage, setPathCopyMessage] = useState<string | null>(null);
  const [instanceName, setInstanceName] = useState(instance?.name ?? "");
  const [versionId, setVersionId] = useState(instance?.versionId ?? "");
  const [ramMb, setRamMb] = useState(instance?.ramMb ?? 4096);
  const [jvmArgsText, setJvmArgsText] = useState(instance?.jvmArgs.join("\n") ?? "");
  const [javaPathText, setJavaPathText] = useState(instance?.javaPath ?? "");
  const [instanceCoverId, setInstanceCoverId] = useState(instance?.coverId ?? "forest");
  const [coverImageBase64, setCoverImageBase64] = useState<string | undefined>();
  const [instanceCoverAccent, setInstanceCoverAccent] = useState(instance?.coverAccent ?? undefined);
  const [coverPreviewUrl, setCoverPreviewUrl] = useState(() => instance ? instanceCoverUrl(instance) : undefined);
  const logsPanelRef = useRef<HTMLPreElement | null>(null);

  useEffect(() => {
    setResults([]);
    setSearched(false);
    setNotice(null);
    setCurseForgeKeyRequired(false);
  }, [source, loader, projectType, instance?.versionId]);

  useEffect(() => {
    if (!catalogOpen || !instance) return;
    let active = true;
    setBusy(true);
    setSearched(false);
    onClearError();
    invoke<ModSearchResult[]>("search_mods", {
      source,
      query: submittedQuery,
      minecraftVersion: instance.versionId,
      loader: projectType === "resourcepack" ? null : loader,
      projectType,
    })
      .then((found) => {
        if (active) {
          setResults(found);
          setSearched(true);
          setNotice(null);
        }
      })
      .catch((reason: unknown) => {
        if (!active) return;
        const message = errorMessage(reason);
        if (source === "curseforge" && message.includes("falta CURSEFORGE_API_KEY")) {
          setCurseForgeKeyRequired(true);
          setSearched(true);
          return;
        }
        onError(message);
      })
      .finally(() => {
        if (active) setBusy(false);
      });
    return () => {
      active = false;
    };
  }, [catalogOpen, source, loader, projectType, instance?.id, instance?.versionId, submittedQuery, searchRequest, onError]);

  useEffect(() => {
    if (projectType === "resourcepack" && source !== "modrinth") setSource("modrinth");
  }, [projectType, source]);

  useEffect(() => {
    if (!pendingModVersion || !instance || !["mod", "resourcepack"].includes(projectType)) {
      setAvailableModVersions([]);
      setSelectedModVersion("");
      return;
    }
    let active = true;
    setLoadingModVersions(true);
    onClearError();
    invoke<ModVersion[]>("list_mod_versions", {
      source: pendingModVersion.source,
      projectId: pendingModVersion.projectId,
      minecraftVersion: instance.versionId,
      loader: projectType === "resourcepack" ? null : loader,
      projectType,
    })
      .then((versions) => {
        if (!active) return;
        setAvailableModVersions(versions);
        setSelectedModVersion(versions[0]?.versionId ?? "");
        if (!versions.length) onError("No hay versiones descargables compatibles con esta instancia.");
      })
      .catch((reason: unknown) => {
        if (active) onError(errorMessage(reason));
      })
      .finally(() => {
        if (active) setLoadingModVersions(false);
      });
    return () => {
      active = false;
    };
  }, [pendingModVersion?.projectId, pendingModVersion?.source, instance?.id, instance?.versionId, loader, projectType, onClearError, onError]);

  useEffect(() => {
    const normalizedQuery = query.trim();
    if (!catalogOpen || normalizedQuery.length === 1 || normalizedQuery === submittedQuery) return;
    const timer = window.setTimeout(() => {
      setSubmittedQuery(normalizedQuery);
      setSearchRequest((request) => request + 1);
    }, 320);
    return () => window.clearTimeout(timer);
  }, [catalogOpen, query, submittedQuery]);

  useEffect(() => {
    if (!instance) {
      setMods([]);
      setResourcePacks([]);
      return;
    }
    let active = true;
    invoke<InstalledMod[]>("list_installed_mods", { instanceId: instance.id })
      .then((availableMods) => {
        if (active) setMods(availableMods);
      })
      .catch((reason: unknown) => {
        if (active) onError(errorMessage(reason));
      });
    return () => {
      active = false;
    };
  }, [instance?.id, onError]);

  useEffect(() => {
    if (!instance) return;
    let active = true;
    invoke<InstalledResourcePack[]>("list_installed_resource_packs", { instanceId: instance.id })
      .then((packs) => {
        if (active) setResourcePacks(packs);
      })
      .catch((reason: unknown) => {
        if (active) onError(errorMessage(reason));
      });
    return () => {
      active = false;
    };
  }, [instance?.id, onError]);

  useEffect(() => {
    setInstalledProjectIds(new Set());
  }, [instance?.id]);

  useEffect(() => {
    if (!instance || loader === "vanilla") {
      setLoaderVersions([]);
      return;
    }
    let active = true;
    invoke<LoaderVersion[]>("list_loader_versions", {
      loader,
      minecraftVersion: instance.versionId,
    })
      .then((available) => {
        if (active) setLoaderVersions(available);
      })
      .catch((reason: unknown) => {
        if (active) onError(errorMessage(reason));
      });
    return () => {
      active = false;
    };
  }, [instance?.versionId, loader, onError]);

  useEffect(() => {
    setLoader(instance?.loader ?? "vanilla");
  }, [instance?.id, instance?.loader]);

  useEffect(() => {
    setDetailTab("summary");
    setSettingsSection("general");
    setCatalogOpen(false);
  }, [instance?.id]);

  useEffect(() => {
    if (!instance || logsRequest?.instanceId !== instance.id) return;
    if (logsRequest.target === "logs") {
      setDetailTab("logs");
    } else {
      setDetailTab("settings");
      setSettingsSection("loader");
    }
  }, [instance?.id, logsRequest?.id, logsRequest?.instanceId, logsRequest?.target]);

  useEffect(() => {
    if (detailTab === "logs" && logsPanelRef.current) {
      logsPanelRef.current.scrollTop = logsPanelRef.current.scrollHeight;
    }
  }, [detailTab, logs]);

  useEffect(() => {
    if (!instance) {
      setLastSessionAt(null);
      return;
    }
    if (launching) return;
    try {
      const stored = window.localStorage.getItem(`aether.last-session.${instance.id}`);
      const timestamp = stored ? Number(stored) : NaN;
      setLastSessionAt(Number.isFinite(timestamp) ? timestamp : null);
    } catch (reason) {
      onError(`No se pudo leer el historial de sesiones: ${errorMessage(reason)}`);
    }
  }, [instance?.id, launching, onError]);

  useEffect(() => {
    if (!instance || openCatalogForInstance?.instanceId !== instance.id) return;
    setDetailTab("mods");
    setProjectType(openCatalogForInstance.projectType);
    setSource(openCatalogForInstance.source);
    setLoader(openCatalogForInstance.loader);
    setCatalogOpen(true);
    onCatalogOpened(instance.id);
  }, [instance?.id, openCatalogForInstance, onCatalogOpened]);

  useEffect(() => {
    setInstanceName(instance?.name ?? "");
    setVersionId(instance?.versionId ?? "");
    setRamMb(instance?.ramMb ?? 4096);
    setJvmArgsText(instance?.jvmArgs.join("\n") ?? "");
    setJavaPathText(instance?.javaPath ?? "");
    setInstanceCoverId(instance?.coverId ?? "forest");
    setCoverImageBase64(undefined);
    setInstanceCoverAccent(instance?.coverAccent ?? undefined);
    setCoverPreviewUrl(instance ? instanceCoverUrl(instance) : undefined);
  }, [
    instance?.id,
    instance?.name,
    instance?.ramMb,
    instance?.versionId,
    instance?.jvmArgs,
    instance?.javaPath,
    instance?.coverId,
    instance?.coverImagePath,
    instance?.coverAccent,
  ]);

  useEffect(() => {
    const currentExists = loaderVersions.some((entry) => entry.version === selectedLoaderVersion);
    if (loaderVersions.length && !currentExists) {
      const preferred = loaderVersions.find((entry) => entry.version === instance?.loaderVersion)
        ?? loaderVersions.find((entry) => entry.stable)
        ?? loaderVersions[0];
      setSelectedLoaderVersion(preferred.version);
    } else if (!loaderVersions.length) {
      setSelectedLoaderVersion("");
    }
  }, [loaderVersions, selectedLoaderVersion, instance?.loaderVersion]);

  function search(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!instance) return;
    const normalizedQuery = query.trim();
    if (normalizedQuery.length === 1) {
      onError("Escribe al menos 2 caracteres o deja la búsqueda vacía para ver los populares.");
      return;
    }
    onClearError();
    setSubmittedQuery(normalizedQuery);
    setSearchRequest((request) => request + 1);
  }

  async function install(projectId: string, selectedVersionId?: string) {
    if (!instance) return;
    if ((projectType === "mod" || projectType === "resourcepack") && !selectedVersionId) {
      const selectedProject = results.find((result) => result.projectId === projectId);
      if (!selectedProject) {
        onError("No se pudo encontrar el contenido seleccionado en los resultados.");
        return;
      }
      setPendingModVersion(selectedProject);
      return;
    }
    setBusy(true);
    if (projectType === "modpack") onLoaderInstallState(true);
    onClearError();
    try {
      if (projectType === "mod") {
        const message = await invoke<string>("install_mod", {
          instanceId: instance.id,
          source,
          projectId,
          minecraftVersion: instance.versionId,
          loader,
          versionId: selectedVersionId ?? null,
          iconUrl: results.find((result) => result.projectId === projectId)?.iconUrl ?? null,
        });
        setNotice(message);
      } else if (projectType === "resourcepack") {
        const message = await invoke<string>("install_resource_pack", {
          instanceId: instance.id,
          projectId,
          minecraftVersion: instance.versionId,
          versionId: selectedVersionId,
        });
        setNotice(message);
        setResourcePacks(await invoke<InstalledResourcePack[]>("list_installed_resource_packs", { instanceId: instance.id }));
      } else {
        const result = await invoke<{ instance: GameInstance; installedFiles: number }>("install_modpack", {
          instanceId: instance.id,
          source,
          projectId,
          loader,
        });
        onInstanceUpdated(result.instance);
        setNotice(`Modpack importado: ${result.installedFiles} archivos de cliente.`);
      }
      setInstalledProjectIds((current) => new Set(current).add(projectId));
      if (projectType !== "resourcepack") {
        setMods(await invoke<InstalledMod[]>("list_installed_mods", { instanceId: instance.id }));
      }
      if (projectType === "mod" || projectType === "resourcepack") setPendingModVersion(null);
    } catch (reason) {
      onError(errorMessage(reason));
    } finally {
      setBusy(false);
      if (projectType === "modpack") onLoaderInstallState(false);
    }
  }

  async function installLoader() {
    if (!instance) return;
    setBusy(true);
    onLoaderInstallState(true);
    onClearError();
    try {
      const updated = loader === "vanilla"
        ? await invoke<GameInstance>("clear_instance_loader", { instanceId: instance.id })
        : await invoke<GameInstance>("install_loader", {
          instanceId: instance.id,
          loader,
          loaderVersion: selectedLoaderVersion,
        });
      onInstanceUpdated(updated);
    } catch (reason) {
      onError(errorMessage(reason));
    } finally {
      setBusy(false);
      onLoaderInstallState(false);
    }
  }

  async function updateMods() {
    if (!instance) return;
    setBusy(true);
    onClearError();
    try {
      const message = await invoke<string>("update_installed_mods", { instanceId: instance.id });
      setNotice(message);
      setMods(await invoke<InstalledMod[]>("list_installed_mods", { instanceId: instance.id }));
    } catch (reason) {
      onError(errorMessage(reason));
    } finally {
      setBusy(false);
    }
  }

  async function remove(filename: string) {
    if (!instance) return;
    setBusy(true);
    onClearError();
    try {
      await invoke("remove_mod", { instanceId: instance.id, filename });
      setMods((current) => current.filter((mod) => mod.filename !== filename));
      setInstalledProjectIds(new Set());
      setPendingModRemoval(null);
    } catch (reason) {
      onError(errorMessage(reason));
      throw reason;
    } finally {
      setBusy(false);
    }
  }

  async function toggleMod(mod: InstalledMod) {
    if (!instance) return;
    setBusy(true);
    onClearError();
    try {
      await invoke("set_mod_enabled", {
        instanceId: instance.id,
        filename: mod.filename,
        enabled: !mod.enabled,
      });
      setMods((current) => current.map((entry) =>
        entry.filename === mod.filename ? { ...entry, enabled: !mod.enabled } : entry,
      ));
    } catch (reason) {
      onError(errorMessage(reason));
    } finally {
      setBusy(false);
    }
  }

  async function removeResourcePack(filename: string) {
    if (!instance) return;
    setBusy(true);
    onClearError();
    try {
      await invoke("remove_resource_pack", { instanceId: instance.id, filename });
      setResourcePacks((current) => current.filter((pack) => pack.filename !== filename));
      setPendingResourcePackRemoval(null);
    } catch (reason) {
      onError(errorMessage(reason));
      throw reason;
    } finally {
      setBusy(false);
    }
  }

  async function saveInstanceSettings(event: FormEvent<HTMLFormElement>, section: "general" | "java" | "advanced") {
    event.preventDefault();
    if (!instance) return;
    setBusy(true);
    onClearError();
    try {
      const updated = await onSaveInstance({
        mode: "edit",
        instanceId: instance.id,
        name: section === "general" ? instanceName : instance.name,
        versionId: section === "general" ? versionId : instance.versionId,
        ramMb: section === "java" ? ramMb : instance.ramMb,
        jvmArgsText: section === "advanced" ? jvmArgsText : instance.jvmArgs.join("\n"),
        coverId: section === "general" ? instanceCoverId : instance.coverId,
        coverImageBase64: section === "general" ? coverImageBase64 : undefined,
        coverAccent: section === "general" ? instanceCoverAccent : instance.coverAccent ?? undefined,
      });
      onInstanceUpdated(updated);
      if (section === "java") {
        const updatedWithJava = await invoke<GameInstance>("set_instance_java_path", {
          instanceId: instance.id,
          javaPath: javaPathText.trim() || null,
        });
        onInstanceUpdated(updatedWithJava);
        setJavaPathText(updatedWithJava.javaPath ?? "");
      }
      setNotice("Cambios guardados.");
    } catch (reason) {
      onError(errorMessage(reason));
    } finally {
      setBusy(false);
    }
  }

  async function copyInstancePath() {
    if (!instance) return;
    try {
      await navigator.clipboard.writeText(instance.gameDirectory);
      setPathCopyMessage("Ruta copiada");
    } catch (reason) {
      onError(`No se pudo copiar la ruta: ${errorMessage(reason)}`);
      setPathCopyMessage(null);
      return;
    }
    window.setTimeout(() => setPathCopyMessage(null), 1800);
  }

  function closeCatalog() {
    setCatalogOpen(false);
    setQuery("");
    setSubmittedQuery("");
    setResults([]);
    setSearched(false);
  }

  async function confirmLoaderChange() {
    setPendingLoaderChange(false);
    await installLoader();
  }

  if (!instance) {
    return (
      <section className="utility-view" aria-labelledby="instance-empty-title">
        <div className="utility-heading">
          <div>
            <p className="eyebrow"><span className="eyebrow-line" /> INSTANCIA</p>
            <h1 id="instance-empty-title">Elige un mundo<br /><span>para continuar.</span></h1>
            <p className="welcome-copy">Cada instancia mantiene sus mods, capturas y ajustes por separado.</p>
          </div>
        </div>
        <button className="create-instance-button" type="button" onClick={onOpenInstances}>
          <LayoutGrid size={15} /> Ver instancias
        </button>
      </section>
    );
  }

  return (
    <section className="mods-view instance-detail-view" aria-labelledby="instance-detail-title">
      <div className={`mods-heading instance-detail-banner cover-${instance.coverId}`} style={instanceCoverStyle(instance)}>
        <div className="instance-detail-cover" style={instanceCoverStyle(instance)} aria-hidden="true" />
        <div className="instance-detail-title">
          <span className={`instance-detail-cover-tile cover-${instance.coverId}`} style={instanceCoverStyle(instance)} aria-hidden="true">
            {instance.coverId !== "custom" && <Package size={23} />}
          </span>
          <h1 id="instance-detail-title">
            <strong>{instance.name}</strong>
            <span>{instance.versionId} · {instance.loader ? `${instance.loader} ${instance.loaderVersion ?? ""}` : "Vanilla"}</span>
          </h1>
          {error && <p className="error-message" role="alert">{error}</p>}
        </div>
        <div className="instance-detail-actions">
          <button className="secondary-button" type="button" onClick={() => void onOpenFolder(instance.id)}>
            <FolderOpen size={14} /> Abrir carpeta
          </button>
          <button className="secondary-button" type="button" onClick={onOpenInstances}>
            <LayoutGrid size={14} /> Instancias
          </button>
          <button
            className="create-instance-button"
            type="button"
            onClick={() => void (installed ? onLaunch() : onInstall())}
            disabled={installing || launching || running || (installed && !account)}
          >
            {launching || installing ? <span className="spinner" /> : <Gamepad2 size={14} />}
            {running ? "En ejecución" : launching ? "Iniciando…" : installing ? "Instalando…" : installed ? "Jugar" : "Instalar"}
          </button>
        </div>
      </div>

      {installing && progress && (
        <div className="install-progress loader-progress" aria-live="polite">
          <div className="progress-heading">
            <span>Preparando esta instancia</span>
            <span>
              {progress.totalBytes
                ? `${Math.min(100, Math.round((progress.downloadedBytes / progress.totalBytes) * 100))}% · ${formatBytes(progress.speedBytesPerSecond)}/s · ${formatEta(progress.etaSeconds)}`
                : `${progress.completed} / ${progress.total} archivos`}
            </span>
          </div>
          <div className="progress-track" role="progressbar" aria-label="Progreso de instalación" aria-valuemin={0} aria-valuemax={progress.totalBytes || progress.total || 1} aria-valuenow={progress.totalBytes ? Math.min(progress.totalBytes, progress.downloadedBytes) : progress.completed}>
            <span style={{ width: `${progress.totalBytes ? Math.min(100, (progress.downloadedBytes / progress.totalBytes) * 100) : progress.total ? (progress.completed / progress.total) * 100 : 0}%` }} />
          </div>
          <p>{progress.currentFile}</p>
        </div>
      )}

      <div className="instance-content-tabs" role="tablist" aria-label="Secciones de la instancia">
        {([
          ["summary", "Resumen", <LayoutGrid size={15} />],
          ["mods", "Mods", <Package size={15} />],
          ["screenshots", "Capturas", <Camera size={15} />],
          ["settings", "Ajustes", <Settings2 size={15} />],
          ["logs", "Logs", <Terminal size={15} />],
        ] as const).map(([tab, label, icon]) => (
          <button
            key={tab}
            id={`instance-tab-${tab}`}
            className={detailTab === tab ? "instance-content-tab active" : "instance-content-tab"}
            type="button"
            role="tab"
            aria-selected={detailTab === tab}
            aria-controls={`instance-panel-${tab}`}
            disabled={installing}
            onClick={() => setDetailTab(tab)}
          >
            {icon}{label}
          </button>
        ))}
      </div>

      {notice && <p className="success-message instance-detail-notice" role="status">{notice}</p>}

      {detailTab === "summary" && <div id="instance-panel-summary" role="tabpanel" aria-labelledby="instance-tab-summary" className="instance-tab-panel">
        <section className="account-card instance-summary-card">
          <div className="instance-summary-intro">
            <div className="instance-summary-path">
              <FolderOpen size={16} aria-hidden="true" />
              <span title={instance.gameDirectory}>{instance.gameDirectory}</span>
              <button className="quiet-button" type="button" onClick={() => void copyInstancePath()} aria-label="Copiar ruta de la instancia">
                <Copy size={14} /> {pathCopyMessage ?? "Copiar ruta"}
              </button>
            </div>
            <span className={installed ? "instance-ready-badge" : "instance-not-ready-badge"}>
              <span /> {installed ? "LISTA PARA JUGAR" : "SIN INSTALAR"}
            </span>
          </div>
          <div className="instance-summary-stats">
              <div><span><Clock3 size={13} /> Tiempo jugado</span><strong>{formatPlayTime(instance.playedSeconds)}</strong></div>
              <div><span><RefreshCw size={13} /> Última sesión</span><strong>{lastSessionAt ? new Date(lastSessionAt).toLocaleString() : "Sin sesiones registradas"}</strong></div>
              <div><span><Package size={13} /> Mods instalados</span><strong>{mods.length}</strong></div>
          </div>
          <div className="instance-summary-quick-links">
            <button className="secondary-button" type="button" onClick={() => setDetailTab("mods")}><Package size={14} /> Ver mods</button>
            <button className="secondary-button" type="button" onClick={() => setDetailTab("logs")}><Terminal size={14} /> Ver logs</button>
            <button className="secondary-button" type="button" onClick={() => { setSettingsSection("general"); setDetailTab("settings"); }}><Settings2 size={14} /> Ajustes</button>
          </div>
        </section>
      </div>}

      {detailTab === "settings" && <div id="instance-panel-settings" role="tabpanel" aria-labelledby="instance-tab-settings" className="instance-tab-panel">
        <div className="instance-settings-layout">
          <nav className="instance-settings-nav" aria-label="Ajustes de instancia">
            {([
              ["general", "General", <Settings2 size={15} />],
              ["java", "Java y memoria", <Terminal size={15} />],
              ["loader", "Loader y versión", <Package size={15} />],
              ["advanced", "Avanzado", <Command size={15} />],
            ] as const).map(([section, label, icon]) => (
              <button key={section} type="button" className={settingsSection === section ? "active" : ""}
                aria-current={settingsSection === section ? "page" : undefined} onClick={() => setSettingsSection(section)}>
                {icon}{label}
              </button>
            ))}
            <button className="instance-settings-delete" type="button" onClick={() => setPendingInstanceDelete(true)}>
              <Trash2 size={15} /> Quitar instancia
            </button>
          </nav>

          <div className="instance-settings-content">
            {settingsSection === "general" && (
              <form className="instance-settings-form" onSubmit={(event) => void saveInstanceSettings(event, "general")}>
                <section className="account-card instance-settings-card">
                  <div className="section-heading"><div className="heading-icon"><Settings2 size={17} /></div>
                    <div><h3>General</h3><p>Nombre, versión y portada de {instance.name}.</p></div>
                  </div>
                  <div className="instance-edit-form">
                    <label className="instance-field">Nombre
                      <input value={instanceName} onChange={(event) => setInstanceName(event.target.value)} required minLength={2} maxLength={32} disabled={saving || busy} />
                    </label>
                    <label className="instance-field">Versión de Minecraft
                      <select value={versionId} onChange={(event) => setVersionId(event.target.value)} disabled={versionsLoading || saving || busy}>
                        {!versions.some((version) => version.id === versionId) && <option value={versionId}>{versionId}</option>}
                        {versions.map((version) => <option key={version.id} value={version.id}>{version.id}</option>)}
                      </select>
                    </label>
                    <div className="instance-cover-field">
                      <span>Portada</span>
                      <InstanceCoverPicker coverId={instanceCoverId} previewUrl={coverPreviewUrl} coverAccent={instanceCoverAccent}
                        disabled={saving || busy}
                        onChange={(coverId, imageBase64, previewUrl, coverAccent) => {
                          setInstanceCoverId(coverId);
                          setCoverImageBase64(imageBase64);
                          setCoverPreviewUrl(previewUrl);
                          setInstanceCoverAccent(coverAccent);
                        }} />
                    </div>
                  </div>
                </section>
                <div className="instance-form-actions instance-settings-save">
                  <button className="create-instance-button" type="submit" disabled={saving || busy || !versionId}>
                    {saving || busy ? <span className="spinner" /> : <Settings2 size={14} />} Guardar cambios
                  </button>
                </div>
              </form>
            )}

            {settingsSection === "java" && (
              <form className="instance-settings-form" onSubmit={(event) => void saveInstanceSettings(event, "java")}>
                <section className="account-card instance-settings-card">
                  <div className="section-heading"><div className="heading-icon"><Terminal size={17} /></div>
                    <div><h3>Java y memoria</h3><p>{instance.javaPath ? "Java configurado para esta instancia." : "Java se detecta automáticamente según Minecraft."}</p></div>
                  </div>
                  <label className="ram-slider-field">
                    <span className="ram-slider-heading"><span>Memoria máxima</span><output>{formatRam(ramMb)}</output></span>
                    <input type="range" min={512} max={32768} step={256} value={ramMb}
                      onChange={(event) => setRamMb(Number(event.target.value))} disabled={saving || busy}
                      style={ramSliderStyle(ramMb)}
                      aria-label="Memoria máxima de Minecraft" aria-valuetext={formatRam(ramMb)} />
                    <span className="ram-slider-scale"><span>512 MB</span><span>32 GB</span></span>
                  </label>
                  <label className="instance-field java-path-field">Ejecutable Java (opcional)
                    <input value={javaPathText} onChange={(event) => setJavaPathText(event.target.value)}
                      placeholder={javaPathPlaceholder()} autoComplete="off" disabled={busy} />
                  </label>
                  <button className="text-button" type="button" onClick={() => setJavaPathText("")} disabled={!javaPathText || busy}>Usar Java automático</button>
                </section>
                <div className="instance-form-actions instance-settings-save">
                  <button className="create-instance-button" type="submit" disabled={saving || busy}>
                    {saving || busy ? <span className="spinner" /> : <Settings2 size={14} />} Guardar cambios
                  </button>
                </div>
              </form>
            )}

            {settingsSection === "loader" && (
              <section className="account-card instance-settings-card loader-settings-block">
                <div className="section-heading"><div className="heading-icon"><Package size={17} /></div>
                  <div><h3>Loader y versión</h3><p>Cambiar el loader reinstalará los archivos de plataforma de esta instancia.</p></div>
                </div>
                <div className="instance-loader-chips settings-loader-chips" role="group" aria-label="Loader de la instancia">
                  {instanceLoaderChoices.map((choice) => (
                    <button key={choice.id} type="button"
                      className={loader === choice.id ? "instance-loader-chip selected" : "instance-loader-chip"}
                      aria-pressed={loader === choice.id} disabled={busy || installing}
                      onClick={() => setLoader(choice.id)}>{choice.name}</button>
                  ))}
                </div>
                {loader !== "vanilla" && (
                  <label className="instance-field">Versión de {loader}
                    <select value={selectedLoaderVersion} onChange={(event) => setSelectedLoaderVersion(event.target.value)}
                      disabled={!loaderVersions.length || busy || installing}>
                      {loaderVersions.map((version) => <option key={version.version} value={version.version}>
                        {version.version}{version.stable ? " · estable" : ""}
                      </option>)}
                    </select>
                  </label>
                )}
                <div className="loader-install-row">
                  {instance.loaderProfileId && <span className="loader-installed-status">
                    Instalado: {instance.loader ? `${instance.loader} ${instance.loaderVersion ?? ""}` : "Vanilla"}
                  </span>}
                  <button className="create-instance-button" type="button"
                    onClick={() => {
                      const currentLoader = instance.loader ?? "vanilla";
                      const versionChanged = loader !== "vanilla" && selectedLoaderVersion !== instance.loaderVersion;
                      if (loader === currentLoader && !versionChanged) {
                        setNotice("El loader ya está actualizado.");
                        return;
                      }
                      setPendingLoaderChange(true);
                    }}
                    disabled={busy || installing || (loader !== "vanilla" && !selectedLoaderVersion)}>
                    {busy || installing ? <span className="spinner" /> : <Settings2 size={14} />} Guardar cambios
                  </button>
                </div>
              </section>
            )}

            {settingsSection === "advanced" && (
              <form className="instance-settings-form" onSubmit={(event) => void saveInstanceSettings(event, "advanced")}>
                <section className="account-card instance-settings-card">
                  <div className="section-heading"><div className="heading-icon"><Command size={17} /></div>
                    <div><h3>Argumentos JVM</h3><p>Opciones avanzadas para el proceso de Minecraft.</p></div>
                  </div>
                  <label className="jvm-args-field">Argumentos JVM (uno por línea)
                    <textarea value={jvmArgsText} onChange={(event) => setJvmArgsText(event.target.value)}
                      placeholder="-XX:+UseG1GC&#10;-XX:MaxGCPauseMillis=50" disabled={saving || busy} />
                    <span>La memoria y el classpath los administra Aether.</span>
                  </label>
                </section>
                <div className="instance-form-actions instance-settings-save">
                  <button className="create-instance-button" type="submit" disabled={saving || busy}>
                    {saving || busy ? <span className="spinner" /> : <Settings2 size={14} />} Guardar cambios
                  </button>
                </div>
              </form>
            )}
          </div>
        </div>
      </div>}

      {detailTab === "screenshots" && <div id="instance-panel-screenshots" role="tabpanel" aria-labelledby="instance-tab-screenshots" className="instance-tab-panel">
        <ScreenshotsView instance={instance} />
      </div>}

      {detailTab === "logs" && <div id="instance-panel-logs" role="tabpanel" aria-labelledby="instance-tab-logs" className="instance-tab-panel">
        <section className="account-card instance-logs-card" aria-label="Consola del juego">
          <div className="section-heading">
            <div className="heading-icon"><Terminal size={17} /></div>
            <div><h3>Consola y logs</h3><p>{running ? "Salida en vivo de Minecraft." : "Salida de la última sesión de Minecraft."}</p></div>
            <span className={running ? "instance-ready-badge" : "instance-not-ready-badge"}><span />{running ? "EN VIVO" : "ÚLTIMA SESIÓN"}</span>
          </div>
          <pre className="instance-log-output" ref={logsPanelRef} aria-live="polite">
            {logs.length ? logs.slice(-300).join("\n") : "Todavía no hay registros de esta sesión."}
          </pre>
        </section>
      </div>}

      {detailTab === "mods" && <div id="instance-panel-mods" role="tabpanel" aria-labelledby="instance-tab-mods" className="instance-tab-panel">
        <div className={catalogOpen ? "instance-mods-layout with-catalog" : "instance-mods-layout"}>
        <div className="instance-mods-main">
          <div className="instance-content-type-switch" role="tablist" aria-label="Tipo de contenido">
            <button type="button" role="tab" aria-selected={projectType === "mod"} className={projectType === "mod" ? "active" : ""}
              onClick={() => setProjectType("mod")} disabled={busy || installing}><Package size={14} /> Mods</button>
            <button type="button" role="tab" aria-selected={projectType === "resourcepack"} className={projectType === "resourcepack" ? "active" : ""}
              onClick={() => setProjectType("resourcepack")} disabled={busy || installing}><ImageIcon size={14} /> Resource packs</button>
            {projectType === "modpack" && (
              <button type="button" role="tab" aria-selected className="active"><LayoutGrid size={14} /> Modpacks</button>
            )}
          </div>

          {projectType === "resourcepack" ? (
            <section className="account-card installed-mods installed-resourcepacks" aria-label="Resource packs instalados">
              <div className="section-heading">
                <div className="heading-icon"><ImageIcon size={17} /></div>
                <div><h3>Resource packs</h3><p>{`${resourcePacks.length} instalado(s) · solo esta instancia`}</p></div>
                <button className="catalog-open-button" type="button" onClick={() => setCatalogOpen(true)} disabled={catalogOpen || busy || installing}>
                  <Plus size={14} /> Buscar en Modrinth
                </button>
              </div>
              {resourcePacks.length ? resourcePacks.map((pack) => (
                <div className="installed-content-item" key={pack.filename}>
                  <div className="installed-mod-icon resourcepack-icon"><ImageIcon size={16} /></div>
                  <div className="installed-mod-copy">
                    <span title={pack.filename}>{pack.filename}</span>
                    <small>Se activa desde las opciones de Minecraft</small>
                  </div>
                  <button className="installed-mod-remove" type="button" disabled={busy}
                    onClick={() => setPendingResourcePackRemoval(pack.filename)} aria-label={`Quitar ${pack.filename}`}>
                    <Trash2 size={14} />
                  </button>
                </div>
              )) : (
                <div className="mods-empty-state">
                  <div className="mods-empty-icon"><ImageIcon size={22} /></div>
                  <strong>Aún no hay resource packs</strong>
                  <span>Busca paquetes compatibles en Modrinth y agrégalos a esta instancia.</span>
                  <button className="secondary-button" type="button" onClick={() => setCatalogOpen(true)} disabled={busy || installing}>
                    <Plus size={14} /> Explorar resource packs
                  </button>
                </div>
              )}
            </section>
          ) : (
            <section className="account-card installed-mods" aria-label="Mods instalados">
              <div className="section-heading">
                <div className="heading-icon"><Package size={17} /></div>
                <div><h3>Mods de la instancia</h3><p>{`${mods.length} archivo(s) · carpeta aislada`}</p></div>
                {instance.loader
                  ? <button className="catalog-open-button" type="button" onClick={() => setCatalogOpen(true)} disabled={catalogOpen || busy || installing}>
                    <Plus size={14} /> Añadir mods
                  </button>
                  : <button className="catalog-open-button" type="button" onClick={() => { setSettingsSection("loader"); setDetailTab("settings"); }}>
                    <Package size={14} /> Elegir un loader
                  </button>}
                <button className="quiet-button" type="button" disabled={!mods.length || busy || installing} onClick={() => void updateMods()}>
                  <RefreshCw size={14} /> Actualizar
                </button>
              </div>
              {mods.length ? mods.map((mod) => (
                <div className="installed-mod" key={mod.filename}>
                  {mod.iconUrl
                    ? <img className="installed-mod-icon" src={mod.iconUrl} alt="" loading="lazy" />
                    : <div className="installed-mod-icon"><Package size={15} /></div>}
                  <div className="installed-mod-copy">
                    <span title={mod.filename}>{mod.filename}</span>
                    <small className={mod.enabled ? "installed-mod-status is-active" : "installed-mod-status"}>
                      <span aria-hidden="true" />{mod.enabled ? "Activo" : "Desactivado"}
                    </small>
                  </div>
                  <button className="installed-mod-toggle" type="button" role="switch" aria-checked={mod.enabled}
                    disabled={busy} onClick={() => void toggleMod(mod)}
                    aria-label={`${mod.enabled ? "Desactivar" : "Activar"} ${mod.filename}`} title={mod.enabled ? "Desactivar mod" : "Activar mod"}>
                    <span aria-hidden="true" />
                  </button>
                  <button className="installed-mod-remove" type="button" disabled={busy} onClick={() => setPendingModRemoval(mod.filename)} aria-label={`Quitar ${mod.filename}`}>
                    <Trash2 size={14} />
                  </button>
                </div>
              )) : (
                <div className="mods-empty-state">
                  <div className="mods-empty-icon"><Package size={22} /></div>
                  <strong>{instance.loader ? "Aún no hay mods instalados" : "Esta instancia todavía no tiene loader"}</strong>
                  <span>{instance.loader ? "Añade contenido compatible con esta versión y loader." : "Elige Fabric, Forge, NeoForge o Quilt para poder añadir mods."}</span>
                  {instance.loader
                    ? <button className="secondary-button" type="button" onClick={() => setCatalogOpen(true)} disabled={busy || installing}><Plus size={14} /> Añadir mods</button>
                    : <button className="secondary-button" type="button" onClick={() => { setSettingsSection("loader"); setDetailTab("settings"); }}><Package size={14} /> Elegir un loader</button>}
                </div>
              )}
            </section>
          )}
        </div>

      {catalogOpen && <section className="account-card mod-catalog" aria-label="Buscar mods">
        <div className="section-heading">
          <div className="heading-icon">{projectType === "resourcepack" ? <ImageIcon size={17} /> : <Search size={17} />}</div>
          <div><h3>{projectType === "resourcepack" ? "Explorar resource packs" : projectType === "modpack" ? "Explorar modpacks" : "Explorar mods"}</h3>
            <p>Resultados para Minecraft {instance.versionId}{projectType === "resourcepack" ? " · Modrinth" : ` · ${loader === "vanilla" ? "sin loader" : loader}`}</p></div>
          <button className="catalog-close-button" type="button" onClick={closeCatalog} aria-label="Cerrar catálogo" title="Cerrar catálogo">
            <X size={16} />
          </button>
        </div>
        <form className="mod-search-form" onSubmit={(event) => void search(event)}>
          <label className="sr-only" htmlFor="mod-query">Buscar contenido de Minecraft</label>
          <div className="catalog-search-field">
            <Search size={16} aria-hidden="true" />
            <input id="mod-query" name="catalog-query" type="search" autoComplete="off" spellCheck={false}
            value={query} onChange={(event) => setQuery(event.target.value)}
            placeholder={`Buscar ${projectType === "resourcepack" ? "resource packs" : projectType === "modpack" ? "modpacks" : "mods"}…`}
              maxLength={120} disabled={installing} />
          </div>
          <select className="catalog-search-select" aria-label="Catálogo de contenido" value={source} onChange={(event) => setSource(event.target.value as "modrinth" | "curseforge")} disabled={busy || installing || projectType === "resourcepack"}>
            <option value="modrinth">Modrinth</option>
          <option value="curseforge" disabled={projectType === "resourcepack"}>CurseForge</option>
          </select>
          <select className="catalog-search-select" aria-label="Tipo de contenido" value={projectType} onChange={(event) => setProjectType(event.target.value as CatalogProjectType)} disabled={busy || installing}>
            <option value="mod">Mods</option>
            <option value="modpack">Modpacks</option>
          <option value="resourcepack">Resource packs</option>
          </select>
          <button className="catalog-search-button" type="submit" disabled={busy || installing || query.trim().length === 1}>
            {busy ? <span className="spinner" /> : <Search size={16} />} <span>{busy ? "Buscando…" : "Buscar"}</span>
          </button>
        </form>
        {curseForgeKeyRequired && source === "curseforge" && (
          <div className="curseforge-unavailable-notice" role="status">
            <span>CurseForge no está configurado en esta instalación. El desarrollador debe configurar su clave o habilitar un proxy seguro.</span>
          </div>
        )}
        {results.length > 0 && (
          <div className="mod-results" aria-live="polite">
            {results.map((result) => (
              <article className="mod-result" key={`${result.source}:${result.projectId}`}>
                {result.iconUrl ? <img src={result.iconUrl} alt="" /> : <div className="mod-icon"><Package size={17} /></div>}
                <div className="mod-result-copy">
                  <strong>{result.title}</strong>
                  <span>{result.description}</span>
                  <small>{result.downloads.toLocaleString()} descargas</small>
                </div>
                <button
                  className={installedProjectIds.has(result.projectId) ? "mod-install-button is-installed" : "mod-install-button"}
                  type="button"
                  disabled={busy || installing || (projectType === "mod" && loader === "vanilla") || installedProjectIds.has(result.projectId)}
                  title={projectType === "mod" && loader === "vanilla" ? "Se necesita un loader para instalar mods" : installedProjectIds.has(result.projectId) ? "Ya está en esta instancia" : "Instalar en esta instancia"}
                  onClick={() => void install(result.projectId)}
                >
                  {installedProjectIds.has(result.projectId) ? <Check size={14} /> : <Plus size={14} />}
                  {installedProjectIds.has(result.projectId) ? "Instalado" : projectType === "modpack" ? "Importar" : projectType === "resourcepack" ? "Añadir" : "Instalar"}
                </button>
              </article>
            ))}
          </div>
        )}
        {results.length === 0 && searched && !busy && !curseForgeKeyRequired && (
          <div className="catalog-empty"><Search size={20} /><strong>Sin resultados en esta búsqueda</strong><span>Prueba otro nombre o cambia la versión del juego.</span></div>
        )}
      </section>}
        </div>
      </div>}

      {pendingModVersion && (
        <div className="confirm-overlay" onMouseDown={(event) => {
          if (event.target === event.currentTarget && !busy) setPendingModVersion(null);
        }}>
          <section className="confirm-dialog catalog-target-dialog" role="dialog" aria-modal="true" aria-labelledby="instance-mod-version-title">
            <div className="catalog-target-icon">{projectType === "resourcepack" ? <ImageIcon size={17} /> : <Package size={17} />}</div>
            <h2 id="instance-mod-version-title">Elige la versión del {projectType === "resourcepack" ? "resource pack" : "mod"}</h2>
            <p>{pendingModVersion.title} · compatible con Minecraft {instance.versionId}{projectType === "resourcepack" ? "" : ` y ${loader}`}.</p>
            <label className="catalog-version-picker">
              <span>Versión para instalar</span>
              <select value={selectedModVersion} onChange={(event) => setSelectedModVersion(event.target.value)} disabled={loadingModVersions || busy || !availableModVersions.length}>
                {loadingModVersions && <option value="">Cargando versiones compatibles…</option>}
                {!loadingModVersions && !availableModVersions.length && <option value="">No hay versiones compatibles</option>}
                {availableModVersions.map((version) => (
                  <option key={version.versionId} value={version.versionId}>
                    {version.version}{version.publishedAt ? ` · ${formatNewsDate(version.publishedAt)}` : ""}
                  </option>
                ))}
              </select>
            </label>
            {error && <p className="error-message confirm-dialog-error" role="alert">{error}</p>}
            <div className="confirm-dialog-actions">
              <button className="secondary-button" type="button" disabled={busy} onClick={() => setPendingModVersion(null)}>Cancelar</button>
              <button className="create-instance-button" type="button" disabled={loadingModVersions || busy || !selectedModVersion} onClick={() => void install(pendingModVersion.projectId, selectedModVersion)}>
                {busy ? <span className="spinner" /> : <Download size={14} />}
                {busy ? "Instalando…" : "Instalar versión"}
              </button>
            </div>
          </section>
        </div>
      )}

      <ConfirmDialog
        open={pendingModRemoval !== null}
        title="Quitar este mod"
        message={pendingModRemoval ? `Se quitará “${pendingModRemoval}” de ${instance?.name ?? "esta instancia"}.` : ""}
        confirmLabel="Quitar mod"
        error={error}
        onCancel={() => setPendingModRemoval(null)}
        onConfirm={() => pendingModRemoval ? remove(pendingModRemoval) : Promise.resolve()}
      />
      <ConfirmDialog
        open={pendingResourcePackRemoval !== null}
        title="Quitar resource pack"
        message={pendingResourcePackRemoval ? `Se quitará “${pendingResourcePackRemoval}” de ${instance.name}.` : ""}
        confirmLabel="Quitar resource pack"
        error={error}
        onCancel={() => setPendingResourcePackRemoval(null)}
        onConfirm={() => pendingResourcePackRemoval ? removeResourcePack(pendingResourcePackRemoval) : Promise.resolve()}
      />
      <ConfirmDialog
        open={pendingInstanceDelete}
        title="Quitar instancia"
        message={`Se eliminará "${instance.name}" y sus archivos de juego. Esta acción no se puede deshacer.`}
        confirmLabel="Quitar instancia"
        error={error}
        onCancel={() => setPendingInstanceDelete(false)}
        onConfirm={() => onDeleteInstance(instance)}
      />
      <ConfirmDialog
        open={pendingLoaderChange}
        title="Cambiar loader"
        message={`Se instalarán los archivos de ${loader === "vanilla" ? "Vanilla" : `${loader} ${selectedLoaderVersion}`} para Minecraft ${instance.versionId}. Esto puede afectar a los mods instalados.`}
        confirmLabel="Aplicar cambio"
        error={error}
        onCancel={() => setPendingLoaderChange(false)}
        onConfirm={confirmLoaderChange}
      />
    </section>
  );
}

type InstancesViewProps = {
  instances: GameInstance[];
  versions: GameVersion[];
  versionsError: string | null;
  versionsLoading: boolean;
  selectedInstanceId: string;
  createRequest: InstanceCreateRequest | null;
  onCreateRequestHandled: (id: number) => void;
  saving: boolean;
  error: string | null;
  signedIn: boolean;
  canLaunch: boolean;
  launching: boolean;
  installing: boolean;
  startingInstanceId: string | null;
  onClearError: () => void;
  onRetryVersions: () => Promise<void>;
  onSave: (form: InstanceForm) => Promise<GameInstance>;
  onDelete: (instance: GameInstance) => Promise<void>;
  onOpenFolder: (instanceId: string) => Promise<void>;
  onPlay: (instance: GameInstance) => Promise<void>;
  onSelect: (instance: GameInstance) => void;
};

function InstancesView({
  instances,
  versions,
  versionsError,
  versionsLoading,
  selectedInstanceId,
  createRequest,
  onCreateRequestHandled,
  saving,
  error,
  signedIn,
  canLaunch,
  launching,
  installing,
  startingInstanceId,
  onClearError,
  onRetryVersions,
  onSave,
  onDelete,
  onOpenFolder,
  onPlay,
  onSelect,
}: InstancesViewProps) {
  const [form, setForm] = useState<InstanceForm | null>(null);
  const modalRef = useRef<HTMLFormElement | null>(null);
  const [pendingDelete, setPendingDelete] = useState<GameInstance | null>(null);
  const [contextMenu, setContextMenu] = useState<{ instance: GameInstance; x: number; y: number } | null>(null);
  const [instanceQuery, setInstanceQuery] = useState("");
  const [modalTab, setModalTab] = useState<InstanceModalTab>("new");
  const [catalogType, setCatalogType] = useState<"mod" | "modpack">("modpack");
  const [catalogSource, setCatalogSource] = useState<"modrinth" | "curseforge">("modrinth");
  const [onlyReleases, setOnlyReleases] = useState(true);
  const [loaderAvailability, setLoaderAvailability] = useState<LoaderAvailability>({
    fabric: { state: "checking" },
    forge: { state: "checking" },
    neoforge: { state: "checking" },
    quilt: { state: "checking" },
  });
  const [loaderVersions, setLoaderVersions] = useState<LoaderVersion[]>([]);
  const [loaderVersionsLoading, setLoaderVersionsLoading] = useState(false);
  const [loaderVersionsError, setLoaderVersionsError] = useState<string | null>(null);
  const [loaderVersionsRequest, setLoaderVersionsRequest] = useState(0);
  const availableVersions = onlyReleases
    ? versions.filter((version) => version.versionType === "release")
    : versions;
  const visibleInstances = instances.filter((instance) => {
    const query = instanceQuery.trim().toLocaleLowerCase();
    return !query || `${instance.name} ${instance.versionId} ${instance.loader ?? "vanilla"}`
      .toLocaleLowerCase()
      .includes(query);
  });

  useEffect(() => {
    if (!contextMenu) return;
    function closeOnEscape(event: KeyboardEvent) {
      if (event.key === "Escape") setContextMenu(null);
    }
    window.addEventListener("keydown", closeOnEscape);
    return () => window.removeEventListener("keydown", closeOnEscape);
  }, [contextMenu]);

  useEffect(() => {
    if (!form) return;
    function manageModalKeyboard(event: KeyboardEvent) {
      if (event.key === "Escape" && !saving) {
        setForm(null);
        return;
      }
      if (event.key !== "Tab") return;
      const modal = modalRef.current;
      if (!modal) return;
      const focusable = Array.from(modal.querySelectorAll<HTMLElement>(
        'button:not(:disabled), input:not([type="file"]):not(:disabled), select:not(:disabled), textarea:not(:disabled), [tabindex]:not([tabindex="-1"])',
      ));
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (!first || !last) return;
      const activeElement = document.activeElement;
      if (event.shiftKey && (activeElement === first || !modal.contains(activeElement))) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && (activeElement === last || !modal.contains(activeElement))) {
        event.preventDefault();
        first.focus();
      }
    }
    document.addEventListener("keydown", manageModalKeyboard);
    return () => document.removeEventListener("keydown", manageModalKeyboard);
  }, [form, saving]);

  useEffect(() => {
    if (form?.mode !== "create" || !form.versionId) return;
    let active = true;
    const loaders: Exclude<InstanceLoader, "vanilla">[] = ["fabric", "forge", "neoforge", "quilt"];
    setLoaderAvailability({
      fabric: { state: "checking" },
      forge: { state: "checking" },
      neoforge: { state: "checking" },
      quilt: { state: "checking" },
    });
    Promise.all(loaders.map(async (id) => {
      try {
        const versionsForLoader = await invoke<LoaderVersion[]>("list_loader_versions", {
          loader: id,
          minecraftVersion: form.versionId,
        });
        return {
          loader: id,
          availability: versionsForLoader.length
            ? { state: "available" as const }
            : { state: "unavailable" as const, reason: `No disponible para Minecraft ${form.versionId}.` },
        };
      } catch (reason) {
        return {
          loader: id,
          availability: { state: "error" as const, reason: errorMessage(reason) },
        };
      }
    })).then((results) => {
      if (!active) return;
      setLoaderAvailability((current) => {
        const next = { ...current };
        results.forEach(({ loader, availability }) => { next[loader] = availability; });
        return next;
      });
    });
    return () => { active = false; };
  }, [form?.mode, form?.versionId]);

  useEffect(() => {
    if (form?.mode !== "create" || !form.loader || form.loader === "vanilla") return;
    const availability = loaderAvailability[form.loader];
    if (availability.state === "unavailable") {
      setForm((current) => current?.mode === "create"
        ? { ...current, loader: "vanilla", loaderVersion: "" }
        : current);
    }
  }, [form?.mode, form?.loader, loaderAvailability]);

  function openCardMenu(event: ReactMouseEvent<HTMLElement>, instance: GameInstance) {
    event.preventDefault();
    const menuWidth = 208;
    const menuHeight = 236;
    setContextMenu({
      instance,
      x: Math.max(8, Math.min(event.clientX, window.innerWidth - menuWidth - 8)),
      y: Math.max(8, Math.min(event.clientY, window.innerHeight - menuHeight - 8)),
    });
  }

  useEffect(() => {
    if (form?.mode !== "create" || !form.loader || form.loader === "vanilla" || !form.versionId) {
      setLoaderVersions([]);
      setLoaderVersionsLoading(false);
      setLoaderVersionsError(null);
      return;
    }

    let active = true;
    const { loader, versionId } = form;
    setLoaderVersions([]);
    setLoaderVersionsLoading(true);
    setLoaderVersionsError(null);
    invoke<LoaderVersion[]>("list_loader_versions", { loader, minecraftVersion: versionId })
      .then((available) => {
        if (!active) return;
        setLoaderVersions(available);
        setForm((current) => {
          if (current?.mode !== "create" || current.loader !== loader || current.versionId !== versionId) {
            return current;
          }
          const selected = available.some((entry) => entry.version === current.loaderVersion)
            ? current.loaderVersion
            : (available.find((entry) => entry.stable) ?? available[0])?.version ?? "";
          return { ...current, loaderVersion: selected };
        });
        if (!available.length) {
          setLoaderVersionsError(`No hay versiones de ${loader} compatibles con Minecraft ${versionId}.`);
        }
      })
      .catch((reason: unknown) => {
        if (active) setLoaderVersionsError(errorMessage(reason));
      })
      .finally(() => {
        if (active) setLoaderVersionsLoading(false);
      });
    return () => {
      active = false;
    };
  }, [form?.mode, form?.loader, form?.versionId, loaderVersionsRequest]);

  function startCreate(initialTab: InstanceModalTab = "new") {
    onClearError();
    setModalTab(initialTab);
    setOnlyReleases(true);
    setCatalogType("modpack");
    setCatalogSource("modrinth");
    setForm({
      mode: "create",
      name: "",
      versionId: versions.find((version) => version.versionType === "release")?.id ?? versions[0]?.id ?? "",
      ramMb: 2048,
      jvmArgsText: "",
      loader: initialTab === "new" ? "vanilla" : "fabric",
      loaderVersion: "",
      coverId: "forest",
    });
  }

  useEffect(() => {
    if (!createRequest) return;
    startCreate(createRequest.tab);
    onCreateRequestHandled(createRequest.id);
  }, [createRequest]);

  function startEdit(instance: GameInstance) {
    onClearError();
    setModalTab("new");
    setForm({
      mode: "edit",
      instanceId: instance.id,
      name: instance.name,
      versionId: instance.versionId,
      ramMb: instance.ramMb,
      jvmArgsText: instance.jvmArgs.join("\n"),
      javaPathText: instance.javaPath ?? "",
      coverId: instance.coverId,
      coverAccent: instance.coverAccent ?? undefined,
      coverPreviewUrl: instanceCoverUrl(instance),
    });
  }

  function startClone(instance: GameInstance) {
    onClearError();
    setModalTab("new");
    setForm({
      mode: "clone",
      instanceId: instance.id,
      name: `${instance.name.slice(0, 25).trimEnd()} copia`.slice(0, 32),
      versionId: instance.versionId,
      ramMb: instance.ramMb,
      jvmArgsText: instance.jvmArgs.join("\n"),
      javaPathText: instance.javaPath ?? "",
      coverId: instance.coverId,
      coverAccent: instance.coverAccent ?? undefined,
      coverPreviewUrl: instanceCoverUrl(instance),
    });
  }

  async function saveForm() {
    if (!form) return;
    if (form.mode === "create") {
      if (
        form.loader !== "vanilla"
        && !(modalTab !== "new" && (modalTab === "import" || catalogType === "modpack"))
        && (!loaderVersions.some((entry) => entry.version === form.loaderVersion) || loaderVersionsLoading)
      ) return;
    }
    try {
      const opensCatalog = form.mode === "create" && modalTab !== "new";
      await onSave({
        ...form,
        javaPathText: form.javaPathText?.trim() || undefined,
        openCatalogAfterCreate: opensCatalog,
        catalogProjectType: modalTab === "import" ? "modpack" : catalogType,
        catalogSource,
      });
      setForm(null);
    } catch {
      // The parent displays the backend validation error.
    }
  }

  function submitForm(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (!form) return;
    void saveForm();
  }

  const nameError = !form
    ? null
    : !form.name.trim()
      ? "Escribe un nombre para la instancia."
      : form.name.trim().length < 2
        ? "El nombre debe tener al menos 2 caracteres."
        : /[<>:"\/\\|?*\x00-\x1F]/.test(form.name)
          ? "El nombre contiene caracteres no permitidos."
          : instances.some((instance) =>
            instance.name.toLocaleLowerCase() === form.name.trim().toLocaleLowerCase()
            && !(form.mode === "edit" && instance.id === form.instanceId),
          )
            ? "Ya existe una instancia con ese nombre."
            : null;
  const opensCatalog = form?.mode === "create" && modalTab !== "new";
  const requiresLoaderInstall = !opensCatalog || (modalTab === "catalog" && catalogType === "mod");
  const selectedLoaderAvailability = form?.mode === "create" && form.loader && form.loader !== "vanilla"
    ? loaderAvailability[form.loader]
    : null;
  const createLoaderReady = !selectedLoaderAvailability
    || (selectedLoaderAvailability.state === "available" && (!requiresLoaderInstall || (
      !loaderVersionsLoading
      && !loaderVersionsError
      && loaderVersions.some((entry) => entry.version === form?.loaderVersion)
    )));
  const selectableVersions = form?.mode === "create" ? availableVersions : versions;
  const canCreateBase = !saving
    && Boolean(form)
    && !nameError
    && selectableVersions.some((version) => version.id === form?.versionId);
  const coverReady = form?.coverId !== "custom" || Boolean(form.coverImageBase64 || (form.coverPreviewUrl && form.coverAccent));
  const canCreate = canCreateBase && createLoaderReady && coverReady;

  return (
    <section className="instances-view" aria-labelledby="instances-title">
      <div className="instances-heading">
        <h1 id="instances-title">Instancias</h1>
        <div className="instances-heading-actions">
          <label className="instances-search">
            <Search size={15} aria-hidden="true" />
            <input
              type="search"
              value={instanceQuery}
              onChange={(event) => setInstanceQuery(event.target.value)}
              placeholder="Buscar instancias"
              aria-label="Buscar instancias"
            />
          </label>
          <div className="instance-count-stamp">
            <strong>{String(instances.length).padStart(2, "0")}</strong>
            <span>{instances.length === 1 ? "INSTANCIA" : "INSTANCIAS"}</span>
          </div>
        </div>
      </div>

      {error && <p className="error-message instances-error" role="alert">{error}</p>}
      {versionsError && (
        <div className="instances-version-error">
          <p className="error-message" role="alert">{versionsError}</p>
          <button className="secondary-button" type="button" onClick={() => void onRetryVersions()} disabled={versionsLoading}>
            {versionsLoading ? <span className="spinner" /> : <RefreshCw size={14} />}
            {versionsLoading ? "Cargando versiones…" : "Reintentar carga de versiones"}
          </button>
        </div>
      )}

      {form && (
        <div
          className="instance-modal-backdrop"
          role="presentation"
          onMouseDown={(event) => {
            if (event.target === event.currentTarget && !saving) setForm(null);
          }}
        >
          <form
            ref={modalRef}
            className="instance-form instance-modal"
            role="dialog"
            aria-modal="true"
            aria-labelledby="instance-modal-title"
            onSubmit={(event) => void submitForm(event)}
            onMouseDown={(event) => event.stopPropagation()}
          >
            <header className="instance-modal-header">
              <div>
                <span className="eyebrow">{form.mode === "create" ? "NUEVA PARTIDA" : form.mode === "clone" ? "DUPLICAR PARTIDA" : "CONFIGURACIÓN"}</span>
                <h2 id="instance-modal-title">{form.mode === "create" ? "Crear instancia" : form.mode === "clone" ? "Clonar instancia" : "Editar instancia"}</h2>
              </div>
              <button className="icon-button" type="button" aria-label="Cerrar" onClick={() => setForm(null)} disabled={saving}>
                <X size={18} />
              </button>
            </header>

            {form.mode === "create" && (
              <div className="instance-modal-tabs" role="tablist" aria-label="Cómo crear la instancia">
                {[
                  { id: "new" as const, label: "Desde cero" },
                  { id: "import" as const, label: "Importar modpack" },
                  { id: "catalog" as const, label: "Desde el catálogo" },
                ].map((tab) => (
                  <button
                    key={tab.id}
                    className={modalTab === tab.id ? "active" : ""}
                    id={`instance-create-tab-${tab.id}`}
                    aria-controls={`instance-create-panel-${tab.id}`}
                    type="button"
                    role="tab"
                    aria-selected={modalTab === tab.id}
                    onClick={() => setModalTab(tab.id)}
                  >
                    {tab.label}
                  </button>
                ))}
              </div>
            )}
            {error && <p className="error-message" role="alert">{error}</p>}

            {form.mode !== "create" ? (
              <div className="instance-edit-form">
                <label className="instance-field">
                  Nombre
                  <input
                    autoFocus
                    maxLength={32}
                    value={form.name}
                    onChange={(event) => setForm({ ...form, name: event.target.value })}
                  />
                  {nameError && <span className="field-error" role="alert">{nameError}</span>}
                </label>
                <label className="instance-field">
                  Versión de Minecraft
                  <select value={form.versionId} onChange={(event) => setForm({ ...form, versionId: event.target.value })}>
                    {versions.map((version) => <option key={version.id} value={version.id}>{version.id}</option>)}
                  </select>
                </label>
                <div className="instance-cover-field">
                  <span>Portada</span>
                  <InstanceCoverPicker
                    coverId={form.coverId}
                    previewUrl={form.coverPreviewUrl}
                    coverAccent={form.coverAccent}
                    disabled={saving}
                    onChange={(coverId, coverImageBase64, coverPreviewUrl, coverAccent) => setForm({
                      ...form,
                      coverId,
                      coverImageBase64,
                      coverPreviewUrl,
                      coverAccent,
                    })}
                  />
                </div>
                <details className="instance-advanced-settings">
                  <summary>Ajustes avanzados <span>Memoria, Java y argumentos JVM</span></summary>
                  <div className="instance-advanced-content">
                    <label className="ram-slider-field">
                      <span className="ram-slider-heading"><span>Memoria máxima</span><output>{formatRam(form.ramMb)}</output></span>
                      <input type="range" min={512} max={32768} step={256} value={form.ramMb}
                        onChange={(event) => setForm({ ...form, ramMb: Number(event.target.value) })}
                        style={ramSliderStyle(form.ramMb)}
                        aria-label="Memoria máxima de Minecraft" aria-valuetext={formatRam(form.ramMb)} />
                      <span className="ram-slider-scale"><span>512 MB</span><span>32 GB</span></span>
                    </label>
                    <label className="instance-field">
                      Ejecutable Java
                      <input value={form.javaPathText ?? ""} onChange={(event) => setForm({ ...form, javaPathText: event.target.value })}
                        placeholder={javaPathPlaceholder()} autoComplete="off" />
                    </label>
                    <label className="jvm-args-field">
                      Argumentos JVM (uno por línea)
                      <textarea maxLength={8192} rows={3} placeholder={"-XX:+UseG1GC\n-Dfile.encoding=UTF-8"}
                        value={form.jvmArgsText} onChange={(event) => setForm({ ...form, jvmArgsText: event.target.value })} />
                      <span>La memoria y el classpath se controlan desde Aether.</span>
                    </label>
                  </div>
                </details>
              </div>
            ) : (
              <div
                className="instance-create-layout"
                id={`instance-create-panel-${modalTab}`}
                role="tabpanel"
                aria-labelledby={`instance-create-tab-${modalTab}`}
              >
                <div className="instance-create-fields">
                  <div className="instance-cover-field">
                    <span>Portada</span>
                    <InstanceCoverPicker
                      coverId={form.coverId}
                      previewUrl={form.coverPreviewUrl}
                      coverAccent={form.coverAccent}
                      disabled={saving}
                      onChange={(coverId, coverImageBase64, coverPreviewUrl, coverAccent) => setForm({
                        ...form,
                        coverId,
                        coverImageBase64,
                        coverPreviewUrl,
                        coverAccent,
                      })}
                    />
                  </div>
                  <label className="instance-field">
                    Nombre
                    <input
                      autoFocus
                      maxLength={32}
                      placeholder="Por ejemplo, Supervivencia"
                      value={form.name}
                      onChange={(event) => setForm({ ...form, name: event.target.value })}
                      aria-invalid={Boolean(nameError)}
                      aria-describedby={nameError ? "instance-name-error" : undefined}
                    />
                    {nameError && <span className="field-error" id="instance-name-error" role="alert">{nameError}</span>}
                  </label>

                  <div className="instance-version-row">
                    <label className="instance-field">
                      Versión de Minecraft
                      <select value={form.versionId} onChange={(event) => setForm({ ...form, versionId: event.target.value, loaderVersion: "" })}>
                        {availableVersions.map((version) => <option key={version.id} value={version.id}>{version.id}</option>)}
                      </select>
                    </label>
                    <button className="instance-release-toggle" type="button" role="switch" aria-checked={onlyReleases}
                      onClick={() => {
                        const nextOnlyReleases = !onlyReleases;
                        setOnlyReleases(nextOnlyReleases);
                        if (nextOnlyReleases && !versions.some((version) => version.id === form.versionId && version.versionType === "release")) {
                          const latestRelease = versions.find((version) => version.versionType === "release");
                          if (latestRelease) setForm({ ...form, versionId: latestRelease.id, loaderVersion: "" });
                        }
                      }}>
                      <span className="switch-track" aria-hidden="true"><span /></span>
                      <span>Solo releases</span>
                    </button>
                  </div>
                  {!versionsLoading && availableVersions.length === 0 && (
                    <span className="field-error" role="alert">No hay versiones disponibles con este filtro.</span>
                  )}

                  <div className="instance-loader-picker">
                    <span className="instance-field-label">Loader</span>
                    <div className="instance-loader-chips" role="group" aria-label="Loader de la instancia">
                      {instanceLoaderChoices.map((choice) => {
                        const availability = choice.id === "vanilla" ? null : loaderAvailability[choice.id];
                        const disabled = Boolean(availability && availability.state !== "available");
                        const reason = availability?.reason
                          ?? (availability?.state === "checking" ? "Comprobando compatibilidad…" : "");
                        return (
                          <button
                            key={choice.id}
                            className={form.loader === choice.id ? "instance-loader-chip selected" : "instance-loader-chip"}
                            type="button"
                            aria-pressed={form.loader === choice.id}
                            disabled={disabled}
                            title={reason || choice.description}
                            onClick={() => setForm({ ...form, loader: choice.id, loaderVersion: "" })}
                          >
                            {choice.name}
                            {choice.id === "fabric" && <small>Recomendado</small>}
                          </button>
                        );
                      })}
                    </div>
                    {opensCatalog && form.loader === "vanilla" && (
                      <span className="field-error">Elige Fabric, Forge, NeoForge o Quilt para abrir un catálogo compatible.</span>
                    )}
                    {form.loader && form.loader !== "vanilla" && (
                      <div className="loader-version-choice instance-loader-version">
                        {loaderVersionsLoading ? (
                          <p className="muted-copy"><span className="spinner" /> Buscando versiones de {form.loader}…</p>
                        ) : loaderVersionsError ? (
                          <div className="instance-loader-error">
                            <span className="field-error" role="alert">{loaderVersionsError}</span>
                            <button className="text-button" type="button" onClick={() => setLoaderVersionsRequest((request) => request + 1)}>Reintentar</button>
                          </div>
                        ) : loaderVersions.length > 0 ? (
                          <label className="instance-field">
                            Versión de {form.loader}
                            <select value={form.loaderVersion ?? ""} onChange={(event) => setForm({ ...form, loaderVersion: event.target.value })}>
                              {loaderVersions.map((entry) => <option key={entry.version} value={entry.version}>
                                {entry.version}{entry.stable ? " · estable" : ""}
                              </option>)}
                            </select>
                          </label>
                        ) : null}
                      </div>
                    )}
                  </div>

                  <details className="instance-advanced-settings">
                    <summary>Ajustes avanzados <span>RAM, Java y argumentos</span></summary>
                    <div className="instance-advanced-content">
                      <label className="ram-slider-field">
                        <span className="ram-slider-heading"><span>Memoria máxima</span><output>{formatRam(form.ramMb)}</output></span>
                        <input type="range" min={512} max={32768} step={256} value={form.ramMb}
                          onChange={(event) => setForm({ ...form, ramMb: Number(event.target.value) })}
                          style={ramSliderStyle(form.ramMb)}
                          aria-label="Memoria máxima de Minecraft" aria-valuetext={formatRam(form.ramMb)} />
                        <span className="ram-slider-scale"><span>512 MB</span><span>32 GB</span></span>
                      </label>
                      <label className="instance-field">
                        Ejecutable Java
                        <input value={form.javaPathText ?? ""} onChange={(event) => setForm({ ...form, javaPathText: event.target.value })}
                          placeholder={javaPathPlaceholder()} autoComplete="off" />
                      </label>
                      <label className="jvm-args-field">
                        Argumentos JVM (uno por línea)
                        <textarea maxLength={8192} rows={3} placeholder={"-XX:+UseG1GC\n-Dfile.encoding=UTF-8"}
                          value={form.jvmArgsText} onChange={(event) => setForm({ ...form, jvmArgsText: event.target.value })} />
                        <span>La memoria y el classpath se controlan desde Aether.</span>
                      </label>
                    </div>
                  </details>

                  {modalTab === "import" && (
                    <section className="instance-catalog-flow">
                      <strong>Importar un modpack</strong>
                      <p>Al crear la instancia se abrirá el catálogo de modpacks compatible con la versión y el loader elegidos.</p>
                      <div className="catalog-provider-picker" role="group" aria-label="Catálogo de modpacks">
                        {(["modrinth", "curseforge"] as const).map((provider) => (
                          <button key={provider} type="button" className={catalogSource === provider ? "selected" : ""}
                            aria-pressed={catalogSource === provider} onClick={() => setCatalogSource(provider)}>
                            {provider === "modrinth" ? "Modrinth" : "CurseForge"}
                          </button>
                        ))}
                      </div>
                    </section>
                  )}

                  {modalTab === "catalog" && (
                    <section className="instance-catalog-flow">
                      <strong>Explorar catálogo</strong>
                      <p>Se abrirá el catálogo con los resultados compatibles con la instancia que estás creando.</p>
                      <div className="catalog-project-picker" role="group" aria-label="Tipo de contenido">
                        {(["mod", "modpack"] as const).map((type) => (
                          <button key={type} type="button" className={catalogType === type ? "selected" : ""}
                            aria-pressed={catalogType === type} onClick={() => setCatalogType(type)}>
                            {type === "mod" ? "Mods" : "Modpacks"}
                          </button>
                        ))}
                      </div>
                      <div className="catalog-provider-picker" role="group" aria-label="Proveedor del catálogo">
                        {(["modrinth", "curseforge"] as const).map((provider) => (
                          <button key={provider} type="button" className={catalogSource === provider ? "selected" : ""}
                            aria-pressed={catalogSource === provider} onClick={() => setCatalogSource(provider)}>
                            {provider === "modrinth" ? "Modrinth" : "CurseForge"}
                          </button>
                        ))}
                      </div>
                    </section>
                  )}
                </div>

                <aside className="instance-live-preview" aria-label="Vista previa de la instancia">
                  <span className="eyebrow">VISTA PREVIA</span>
                  <div
                    className={`instance-live-preview-art cover-${form.coverId}`}
                    style={{
                      ...(form.coverId === "custom" && form.coverPreviewUrl
                        ? { backgroundImage: `linear-gradient(0deg, rgba(8, 12, 15, .82), rgba(8, 12, 15, .08)), url("${form.coverPreviewUrl}")` }
                        : {}),
                      ...(form.coverAccent ? { "--cover-accent": form.coverAccent } : {}),
                    } as CSSProperties}
                  >
                    <span>{form.coverId === "custom" ? "CUSTOM" : form.coverId.toUpperCase()}</span>
                  </div>
                  <strong>{form.name.trim() || "Nombre de instancia"}</strong>
                  <span className="instance-live-preview-version">{form.versionId || "Versión"} · {instanceLoaderChoices.find((choice) => choice.id === form.loader)?.name ?? "Vanilla"}</span>
                </aside>
              </div>
            )}

            <footer className="instance-modal-footer">
              <button className="secondary-button" type="button" onClick={() => setForm(null)} disabled={saving}>Cancelar</button>
              <button className="create-instance-button" type="submit"
                disabled={!canCreate || (opensCatalog && form.mode === "create" && form.loader === "vanilla")}>
                {saving ? <span className="spinner" /> : <Plus size={15} />}
                {saving ? (form.mode === "create" ? "Creando…" : "Guardando…")
                  : form.mode === "create"
                  ? opensCatalog ? modalTab === "import" ? "Crear y buscar modpack" : "Crear y abrir catálogo" : "Crear instancia"
                    : form.mode === "edit" ? "Guardar cambios" : "Crear copia"}
              </button>
            </footer>
          </form>
        </div>
      )}

      {instances.length > 0 ? (
        visibleInstances.length > 0 ? (
          <div className="instances-grid">
            {visibleInstances.map((instance) => {
              const selected = instance.id === selectedInstanceId;
              const isStarting = instance.id === startingInstanceId;
              const playLabel = isStarting
                ? installing ? "Descargando…" : launching ? "Iniciando…" : "Preparando…"
                : "Jugar";
              return (
                <article
                  className={selected ? `instance-card selected cover-${instance.coverId}` : `instance-card cover-${instance.coverId}`}
                  key={instance.id}
                  onContextMenu={(event) => openCardMenu(event, instance)}
                >
                  <button className="instance-card-open" type="button" onClick={() => onSelect(instance)}
                    aria-label={`Abrir instancia ${instance.name}`} />
                  <div className={`instance-world-art cover-${instance.coverId}`} style={instanceCoverStyle(instance)} aria-hidden="true">
                    <div className="world-art-grid" />
                    <div className="world-art-sun" />
                    <div className="world-art-ridge ridge-back" />
                    <div className="world-art-ridge ridge-front" />
                    {selected && <span className="instance-last-badge">RECIENTE</span>}
                  </div>
                  <div className="instance-card-content">
                    <h2 className="instance-card-name">{instance.name}</h2>
                    <span className="instance-card-version">
                      {instance.versionId} · {(instance.loader ?? "vanilla").toUpperCase()}
                    </span>
                    <div className="instance-card-footer">
                      <span className="instance-play-time" title="Tiempo jugado">
                        <Clock3 size={13} /> {formatPlayTime(instance.playedSeconds)}
                      </span>
                      <button
                        className={`${selected ? "select-instance-button" : "secondary-button"} instance-play-button`}
                        type="button"
                        onClick={() => void onPlay(instance)}
                        disabled={!canLaunch || startingInstanceId !== null}
                        aria-busy={isStarting}
                        title={!signedIn ? "Inicia sesión con Microsoft para jugar" : !canLaunch ? "Espera a que termine la acción actual" : `Jugar en ${instance.name}`}
                      >
                        {isStarting ? <span className="spinner" /> : <Gamepad2 size={14} />}
                        <span>{playLabel}</span>
                      </button>
                      <button
                        className="instance-icon-button instance-menu-trigger"
                        type="button"
                        aria-label={`Más acciones para ${instance.name}`}
                        title="Más acciones"
                        onClick={(event) => openCardMenu(event, instance)}
                      >
                        <MoreHorizontal size={17} />
                      </button>
                    </div>
                  </div>
                </article>
              );
            })}
            <button
              className="instance-new-card"
              type="button"
              onClick={() => startCreate()}
              disabled={saving || versions.length === 0}
              title={versions.length === 0 ? "Las versiones de Minecraft aún no están disponibles" : "Crear una nueva instancia"}
            >
              <span className="instance-new-card-icon"><Plus size={20} /></span>
              <strong>Nueva instancia</strong>
              <small>Elige versión, loader y portada</small>
            </button>
          </div>
        ) : (
          <div className="instances-no-results">
            <Search size={20} />
            <p>No hay instancias que coincidan con “{instanceQuery.trim()}”.</p>
            <button className="quiet-button" type="button" onClick={() => setInstanceQuery("")}>Limpiar búsqueda</button>
          </div>
        )
      ) : (
        <div className="instances-empty">
          <div className="heading-icon"><LayoutGrid size={18} /></div>
          <h2>Aún no tienes instancias</h2>
          <p>Crea una para separar versiones, ajustes y mundos.</p>
          <button
            className="create-instance-button"
            type="button"
            onClick={() => startCreate()}
            disabled={saving || versions.length === 0}
            title={versions.length === 0 ? "Las versiones de Minecraft aún no están disponibles" : "Crear tu primera instancia"}
          >
            <Plus size={15} /> Crear tu primera instancia
          </button>
          {versionsLoading && <span className="instances-empty-note"><span className="spinner" /> Cargando versiones oficiales…</span>}
          {!versionsLoading && !versionsError && versions.length === 0 && (
            <span className="instances-empty-note">No hay versiones oficiales disponibles.</span>
          )}
        </div>
      )}
      {contextMenu && (
        <>
          <button
            className="instance-context-dismiss"
            type="button"
            aria-label="Cerrar menú de acciones"
            onClick={() => setContextMenu(null)}
          />
          <div
            className="instance-context-menu"
            role="menu"
            aria-label={`Acciones para ${contextMenu.instance.name}`}
            style={{ left: contextMenu.x, top: contextMenu.y }}
          >
            <button type="button" role="menuitem" disabled={!canLaunch} onClick={() => { setContextMenu(null); void onPlay(contextMenu.instance); }}>
              <Gamepad2 size={15} /> Jugar
            </button>
            <button type="button" role="menuitem" onClick={() => { setContextMenu(null); void onOpenFolder(contextMenu.instance.id); }}>
              <FolderOpen size={15} /> Abrir carpeta
            </button>
            <button type="button" role="menuitem" onClick={() => { setContextMenu(null); onSelect(contextMenu.instance); }}>
              <ArrowUpRight size={15} /> Abrir instancia
            </button>
            <button type="button" role="menuitem" onClick={() => { setContextMenu(null); startEdit(contextMenu.instance); }}>
              <Pencil size={15} /> Editar ajustes
            </button>
            <button type="button" role="menuitem" onClick={() => { setContextMenu(null); startClone(contextMenu.instance); }}>
              <Copy size={15} /> Duplicar
            </button>
            <button className="danger" type="button" role="menuitem" onClick={() => { setPendingDelete(contextMenu.instance); setContextMenu(null); }}>
              <Trash2 size={15} /> Eliminar
            </button>
          </div>
        </>
      )}
      <p className="instances-retention-note">Al eliminar una instancia también se borran su carpeta, mods, mundos y capturas.</p>
      <ConfirmDialog
        open={pendingDelete !== null}
        title="Eliminar instancia y archivos"
        message={pendingDelete ? `Se borrará “${pendingDelete.name}” y todo su contenido local, incluidos mods, mundos, capturas y configuración. Esta acción no se puede deshacer.` : ""}
        confirmLabel="Eliminar instancia"
        error={error}
        onCancel={() => setPendingDelete(null)}
        onConfirm={() => pendingDelete ? onDelete(pendingDelete).then(() => setPendingDelete(null)) : Promise.resolve()}
      />
    </section>
  );
}

function ConfirmDialog({
  open,
  title,
  message,
  confirmLabel,
  error,
  onCancel,
  onConfirm,
}: {
  open: boolean;
  title: string;
  message: string;
  confirmLabel: string;
  error: string | null;
  onCancel: () => void;
  onConfirm: () => Promise<void>;
}) {
  const [busy, setBusy] = useState(false);
  const cancelButtonRef = useRef<HTMLButtonElement | null>(null);
  const confirmButtonRef = useRef<HTMLButtonElement | null>(null);
  const onCancelRef = useRef(onCancel);
  onCancelRef.current = onCancel;

  useEffect(() => {
    if (!open) return;
    cancelButtonRef.current?.focus();
    function onKeyDown(event: KeyboardEvent) {
      if (event.key === "Escape" && !busy) {
        onCancelRef.current();
        return;
      }
      if (event.key !== "Tab") return;
      const first = cancelButtonRef.current;
      const last = confirmButtonRef.current;
      if (!first || !last) return;
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    }
    document.addEventListener("keydown", onKeyDown);
    return () => document.removeEventListener("keydown", onKeyDown);
  }, [busy, open]);

  if (!open) return null;

  async function confirm() {
    setBusy(true);
    try {
      await onConfirm();
    } catch {
      // The calling view displays the operation error.
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="confirm-overlay" onMouseDown={(event) => {
      if (event.target === event.currentTarget && !busy) onCancel();
    }}>
      <section className="confirm-dialog" role="alertdialog" aria-modal="true" aria-labelledby="confirm-dialog-title" aria-describedby="confirm-dialog-description">
        <div className="confirm-dialog-icon"><Trash2 size={18} /></div>
        <h2 id="confirm-dialog-title">{title}</h2>
        <p id="confirm-dialog-description">{message}</p>
        {error && <p className="error-message confirm-dialog-error" role="alert">{error}</p>}
        <div className="confirm-dialog-actions">
          <button ref={cancelButtonRef} className="secondary-button" type="button" onClick={onCancel} disabled={busy}>Cancelar</button>
          <button ref={confirmButtonRef} className="danger-button" type="button" onClick={() => void confirm()} disabled={busy}>
            {busy ? <span className="spinner" /> : <Trash2 size={14} />}
            {busy ? "Quitando…" : confirmLabel}
          </button>
        </div>
      </section>
    </div>
  );
}

function errorMessage(reason: unknown): string {
  if (typeof reason === "string") return reason;
  if (reason instanceof Error) return reason.message;
  return "No se pudo completar la operación. Inténtalo de nuevo.";
}

function formatNewsDate(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return "Fecha desconocida";
  return date.toLocaleDateString("es-ES", {
    day: "numeric",
    month: "short",
    year: "numeric",
  });
}

function formatRam(megabytes: number): string {
  const gigabytes = megabytes / 1024;
  return `${Number.isInteger(gigabytes) ? gigabytes : gigabytes.toFixed(1)} GB`;
}

function ramSliderStyle(megabytes: number): CSSProperties {
  const progress = Math.min(100, Math.max(0, ((megabytes - 512) / (32768 - 512)) * 100));
  return { "--ram-progress": `${progress}%` } as CSSProperties;
}

function formatPlayTime(totalSeconds: number): string {
  const totalMinutes = Math.floor(Math.max(0, totalSeconds) / 60);
  if (totalMinutes < 60) return `${totalMinutes} min`;
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  return minutes ? `${hours} h ${minutes} min` : `${hours} h`;
}

function javaPathPlaceholder(): string {
  return /windows/i.test(navigator.userAgent)
    ? "C:\\Program Files\\Java\\bin\\java.exe"
    : "/usr/lib/jvm/java/bin/java";
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const units = ["KB", "MB", "GB"];
  let value = bytes / 1024;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024;
    unitIndex += 1;
  }
  return `${value.toFixed(value >= 10 ? 0 : 1)} ${units[unitIndex]}`;
}

function formatEta(seconds: number | null): string {
  if (seconds === null) return "calculando";
  if (seconds < 60) return `${seconds} s`;
  const minutes = Math.floor(seconds / 60);
  const remainder = seconds % 60;
  return remainder ? `${minutes} min ${remainder} s` : `${minutes} min`;
}

export default App;
