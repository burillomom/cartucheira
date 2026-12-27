import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Backpack,
  Maximize2,
  Printer,
  RefreshCw,
  X,
} from "lucide-react";
import { useCartridgeBay } from "./hooks/useCartridgeBay";
import { useGamepad } from "./hooks/useGamepad";
import { HardwareDock } from "./components/HardwareDock";
import { LibraryView } from "./components/LibraryView";
import { EmulatorVault } from "./components/EmulatorVault";
import { StorageXRayView } from "./components/StorageXRayView";
import { DiagnosticsSteamView } from "./components/DiagnosticsSteamView";
import { CartucheiraWordmark } from "./components/CartucheiraBrand";
import { SaveVaultView } from "./components/SaveVaultView";
import { GameDetailDrawer } from "./components/GameDetailDrawer";
import { DriveSettingsModal } from "./components/DriveSettingsModal";
import { CartridgeWaitModal } from "./components/CartridgeWaitModal";
import { TripPlannerModal } from "./components/TripPlannerModal";
import { LabelPrinterModal } from "./components/LabelPrinterModal";
import type { AppStateSnapshot, Drive, EjectResult, Game, LaunchResult } from "./types";

type Tab = "library" | "emulators" | "xray" | "steam" | "saves";

export default function App() {
  const {
    state,
    setState,
    loading,
    refreshing,
    error,
    moveProgress,
    coldProgress,
    homelabHealth,
    pendingQueue,
    refreshHomelab,
    toast,
    showToast,
    refresh,
  } = useCartridgeBay();

  const [tab, setTab] = useState<Tab>("library");
  const [selectedDriveId, setSelectedDriveId] = useState<string | null>(null);
  const [selectedGame, setSelectedGame] = useState<Game | null>(null);
  const [editingDrive, setEditingDrive] = useState<Drive | null>(null);
  const [waitingLaunch, setWaitingLaunch] = useState<{ game: Game; preferSteam: boolean } | null>(null);
  const [movingGame, setMovingGame] = useState<Game | null>(null);
  const [moveTargetDriveId, setMoveTargetDriveId] = useState<string>("");
  const [deleteSource, setDeleteSource] = useState(true);
  const [archivingGame, setArchivingGame] = useState<Game | null>(null);
  const [archiveDeleteLocal, setArchiveDeleteLocal] = useState(false);
  const [showTripModal, setShowTripModal] = useState(false);
  const [showLabelModal, setShowLabelModal] = useState(false);
  const [consoleMode, setConsoleMode] = useState(false);

  const { connectedName } = useGamepad({
    enabled: consoleMode || !!waitingLaunch,
    onCancel: () => {
      if (waitingLaunch) setWaitingLaunch(null);
      else if (selectedGame) setSelectedGame(null);
      else if (showTripModal) setShowTripModal(false);
      else if (showLabelModal) setShowLabelModal(false);
    },
  });

  useEffect(() => {
    if (!waitingLaunch || !state) return;
    const g = state.games.find((x) => x.id === waitingLaunch.game.id);
    if (g && g.is_online) {
      const pending = waitingLaunch;
      setWaitingLaunch(null);
      handleLaunchGame(g, pending.preferSteam);
    }
  }, [state, waitingLaunch]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "F11") {
        e.preventDefault();
        toggleConsoleMode();
      }
      if (e.key === "Escape") {
        setWaitingLaunch(null);
        setSelectedGame(null);
        setEditingDrive(null);
        setMovingGame(null);
        setShowTripModal(false);
        setShowLabelModal(false);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [consoleMode]);

  const toggleConsoleMode = async () => {
    setConsoleMode((v) => !v);
    try {
      await invoke("cmd_toggle_fullscreen");
    } catch {
      /* ignore */
    }
  };

  const handleLaunchGame = async (game: Game, preferSteam = true) => {
    try {
      const res = await invoke<LaunchResult>("cmd_launch_game", {
        gameId: game.id,
        preferSteamConsole: preferSteam,
      });
      if (res.status === "wait_for_drive") {
        setWaitingLaunch({ game, preferSteam });
      } else if (res.status === "launched") {
        showToast(res.message, "ok");
      } else {
        showToast(res.message, "error");
      }
    } catch (e) {
      showToast(String(e), "error");
    }
  };

  const handleSaveDrive = async (req: {
    id: string;
    nickname: string;
    color: string;
    bay_code: string;
    drive_type_override: string | null;
    auto_mount: boolean;
    is_hidden: boolean;
    custom_scan_paths: string[];
  }) => {
    try {
      const snap = await invoke<AppStateSnapshot>("update_drive", { req });
      setState(snap);
      showToast("Drive atualizado.", "ok");
    } catch (e) {
      showToast(String(e), "error");
    }
  };

  const handleBenchmark = async (drive: Drive) => {
    try {
      const mbps = await invoke<number>("cmd_benchmark_drive", { driveId: drive.id });
      showToast(`${drive.nickname}: ${mbps.toFixed(0)} MB/s de leitura sequencial.`, "ok");
      refresh(true);
      return mbps;
    } catch (e) {
      showToast(String(e), "error");
      return null;
    }
  };

  const handleMountDrive = async (drive: Drive) => {
    try {
      await invoke("cmd_mount_drive", { driveId: drive.id });
      showToast(`${drive.nickname} montado.`, "ok");
      refresh(true);
    } catch (e) {
      showToast(String(e), "error");
    }
  };

  const handleEjectDrive = async (drive: Drive) => {
    try {
      const res = await invoke<EjectResult>("cmd_eject_drive", {
        driveId: drive.id,
        forceKillWine: false,
      });
      if (res.ok) {
        showToast(res.message, "ok");
        refresh(true);
      } else {
        showToast(
          `${res.message}${res.blocking_processes.length ? ` (${res.blocking_processes.join(", ")})` : ""}`,
          "warn"
        );
      }
    } catch (e) {
      showToast(String(e), "error");
    }
  };

  const handleSaveGamePrefs = async (game: Game, patch: Partial<Game>) => {
    try {
      const snap = await invoke<AppStateSnapshot>("update_game", {
        req: {
          id: game.id,
          proton_version: patch.proton_version ?? null,
          use_nvidia_offload: patch.use_nvidia_offload ?? game.use_nvidia_offload,
          use_gamemode: patch.use_gamemode ?? game.use_gamemode,
          use_mangohud: patch.use_mangohud ?? game.use_mangohud,
          use_gamescope: patch.use_gamescope ?? game.use_gamescope,
          is_favorite: patch.is_favorite ?? game.is_favorite,
          launch_options: patch.launch_options ?? null,
        },
      });
      setState(snap);
      const updated = snap.games.find((x) => x.id === game.id);
      if (updated) setSelectedGame(updated);
      showToast("Configurações salvas.", "ok");
    } catch (e) {
      showToast(String(e), "error");
    }
  };

  const handleConfirmMove = async () => {
    if (!movingGame || !moveTargetDriveId) return;
    const g = movingGame;
    const targetId = moveTargetDriveId;
    setMovingGame(null);
    setTab("xray");
    try {
      const msg = await invoke<string>("cmd_move_game", {
        gameId: g.id,
        targetDriveId: targetId,
        deleteSource,
      });
      showToast(msg, "ok");
      refresh(true);
    } catch (e) {
      showToast(String(e), "error");
    }
  };

  const handleConfirmArchive = async () => {
    if (!archivingGame) return;
    const g = archivingGame;
    const del = archiveDeleteLocal;
    setArchivingGame(null);
    setTab("saves");
    try {
      showToast(`Compactando e enviando ${g.title} ao NAS.`, "ok");
      await invoke("cmd_archive_game_homelab", {
        gameId: g.id,
        deleteLocal: del,
      });
      showToast(
        del
          ? `${g.title} arquivado no NAS. Cópia local removida do SSD.`
          : `${g.title} arquivado no NAS. Cópia local mantida.`,
        "ok"
      );
      refresh(true);
      refreshHomelab();
    } catch (e) {
      showToast(String(e), "error");
    }
  };

  const criticalCount = (state?.diagnostics || []).filter((d) => d.severity === "critical").length;

  const navItems: { id: Tab; label: string; badge?: number }[] = [
    { id: "library", label: "Biblioteca" },
    { id: "emulators", label: "Emuladores" },
    { id: "xray", label: "Armazenamento" },
    { id: "steam", label: "Steam", badge: criticalCount > 0 ? criticalCount : undefined },
    { id: "saves", label: "Homelab" },
  ];

  const candidateMoveDrives = (state?.drives || []).filter(
    (d) => d.is_online && d.is_mounted && d.id !== movingGame?.drive_id
  );

  return (
    <div className={`cb-shell ${consoleMode ? "console-mode" : ""}`}>
      <header className="cb-header shrink-0 bg-paper border-b border-rule z-30">
        <div className="cb-container h-14 flex items-center justify-between gap-4">
          <div className="flex items-center gap-8 min-w-0">
            <a
              href="#biblioteca"
              aria-label="Cartucheira, início"
              onClick={(e) => {
                e.preventDefault();
                setTab("library");
                setSelectedDriveId(null);
              }}
              className="whitespace-nowrap shrink-0 no-underline"
            >
              <CartucheiraWordmark />
            </a>

            <nav aria-label="Navegação principal" className="flex items-center gap-1 overflow-x-auto">
              {navItems.map((item) => {
                const active = tab === item.id;
                return (
                  <button
                    key={item.id}
                    type="button"
                    onClick={() => setTab(item.id)}
                    aria-current={active ? "page" : undefined}
                    className={`h-14 px-3 text-sm font-medium whitespace-nowrap border-b-2 cursor-pointer transition-colors duration-150 ${
                      active
                        ? "text-ink border-accent"
                        : "text-muted border-transparent hover:text-ink"
                    }`}
                  >
                    <span>{item.label}</span>
                    {item.badge !== undefined && (
                      <span className="ml-1.5 text-xs text-danger cb-num">{item.badge}</span>
                    )}
                  </button>
                );
              })}
            </nav>
          </div>

          <div className="flex items-center gap-1 shrink-0">
            {connectedName && (
              <span className="text-xs text-accent mr-2 whitespace-nowrap">Controle ativo</span>
            )}
            <button
              type="button"
              onClick={() => setShowTripModal(true)}
              title="Modo mochila"
              aria-label="Abrir modo mochila"
              className="cb-btn cb-btn-sm cb-btn-ghost"
            >
              <Backpack className="w-4 h-4" />
            </button>
            <button
              type="button"
              onClick={() => setShowLabelModal(true)}
              title="Etiquetas físicas"
              aria-label="Imprimir etiquetas"
              className="cb-btn cb-btn-sm cb-btn-ghost"
            >
              <Printer className="w-4 h-4" />
            </button>
            <button
              type="button"
              onClick={() => refresh()}
              title="Reescanear drives e jogos"
              aria-label="Atualizar biblioteca"
              className="cb-btn cb-btn-sm cb-btn-ghost"
            >
              <RefreshCw className={`w-4 h-4 ${refreshing ? "animate-spin text-accent" : ""}`} />
            </button>
            <button
              type="button"
              onClick={() => invoke("cmd_open_steam_bigpicture")}
              className="cb-btn cb-btn-sm cb-btn-secondary ml-1"
            >
              Steam Console
            </button>
            <button
              type="button"
              onClick={toggleConsoleMode}
              title="Tela cheia e controle (F11)"
              aria-label="Alternar modo controle"
              className={`cb-btn cb-btn-sm ${
                consoleMode ? "cb-btn-primary" : "cb-btn-ghost"
              }`}
            >
              <Maximize2 className="w-4 h-4" />
            </button>
          </div>
        </div>
      </header>

      {state && (
        <HardwareDock
          drives={state.drives}
          selectedDriveId={selectedDriveId}
          onSelectDrive={setSelectedDriveId}
          onEditDrive={setEditingDrive}
          onMountDrive={handleMountDrive}
          onEjectDrive={handleEjectDrive}
          homelabHealth={homelabHealth}
          onOpenHomelab={() => setTab("saves")}
        />
      )}

      <main className="cb-main-scroll w-full">
        <div className="cb-container py-8">
          {loading ? (
            <div className="py-24 flex flex-col items-center justify-center gap-3 text-muted">
              <RefreshCw className="w-5 h-5 animate-spin text-accent" />
              <p className="text-sm">Lendo drives, Steam, Heroic, Hydra e emuladores…</p>
            </div>
          ) : error ? (
            <div className="py-16 border-t border-b border-danger">
              <h1 className="cb-head text-2xl text-ink">Não foi possível carregar o estado do sistema</h1>
              <p className="text-sm text-danger mt-2">{error}</p>
            </div>
          ) : state ? (
            <>
              {tab === "library" && (
                <LibraryView
                  games={state.games}
                  selectedDriveId={selectedDriveId}
                  onSelectGame={setSelectedGame}
                  onLaunchGame={(g) => handleLaunchGame(g, true)}
                  consoleMode={consoleMode}
                />
              )}
              {tab === "emulators" && (
                <EmulatorVault
                  games={state.games}
                  emulators={state.emulators}
                  onSelectGame={setSelectedGame}
                  onLaunchGame={(g) => handleLaunchGame(g, false)}
                />
              )}
              {tab === "xray" && (
                <StorageXRayView
                  games={state.games}
                  drives={state.drives}
                  moveProgress={moveProgress}
                  onOpenMoveModal={(g) => {
                    setMovingGame(g);
                    const first = state.drives.find(
                      (d) => d.is_online && d.is_mounted && d.id !== g.drive_id
                    );
                    setMoveTargetDriveId(first?.id || "");
                  }}
                  onShowToast={showToast}
                />
              )}
              {tab === "steam" && (
                <DiagnosticsSteamView
                  diagnostics={state.diagnostics}
                  games={state.games}
                  steamRunning={state.steam_running}
                  onUpdatedState={setState}
                  onShowToast={showToast}
                />
              )}
              {tab === "saves" && (
                <SaveVaultView
                  drives={state.drives}
                  homelabHealth={homelabHealth}
                  pendingQueue={pendingQueue}
                  coldProgress={coldProgress}
                  onRefreshHomelab={refreshHomelab}
                  onRefreshLibrary={() => refresh(true)}
                  onShowToast={showToast}
                />
              )}
            </>
          ) : null}
        </div>
      </main>

      <GameDetailDrawer
        game={selectedGame}
        drives={state?.drives || []}
        protonVersions={state?.proton_versions || []}
        onClose={() => setSelectedGame(null)}
        onLaunch={handleLaunchGame}
        onSavePreferences={handleSaveGamePrefs}
        onOpenMoveModal={(g) => {
          setMovingGame(g);
          const first = state?.drives.find(
            (d) => d.is_online && d.is_mounted && d.id !== g.drive_id
          );
          setMoveTargetDriveId(first?.id || "");
        }}
        onOpenFolder={(path) => invoke("cmd_open_in_dolphin", { path })}
        onArchiveToNas={(g) => {
          setSelectedGame(null);
          setArchiveDeleteLocal(false);
          setArchivingGame(g);
        }}
        onSnapshotSave={async (g) => {
          try {
            const res = await invoke<{ deduplicated: boolean }>("cmd_upload_save_snapshot", {
              gameId: g.id,
              gameTitle: g.title,
              source: g.source === "emulator" ? "ryujinx" : "vault",
              note: "Snapshot manual",
            });
            showToast(
              res.deduplicated
                ? `Save de ${g.title} já estava atualizado no homelab.`
                : `Snapshot de ${g.title} salvo no homelab.`,
              "ok"
            );
            refreshHomelab();
          } catch (e) {
            showToast(String(e), "error");
          }
        }}
      />

      {editingDrive && (
        <DriveSettingsModal
          drive={editingDrive}
          onClose={() => setEditingDrive(null)}
          onSave={handleSaveDrive}
          onBenchmark={handleBenchmark}
        />
      )}

      {waitingLaunch && (
        <CartridgeWaitModal
          game={waitingLaunch.game}
          drive={state?.drives.find((d) => d.id === waitingLaunch.game.drive_id)}
          onCancel={() => setWaitingLaunch(null)}
        />
      )}

      {movingGame && (
        <div
          className="fixed inset-0 z-40 flex items-center justify-center bg-overlay p-4"
          onClick={() => setMovingGame(null)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="cb-modal-enter cb-modal-panel w-full max-w-md bg-paper-2 p-6 space-y-5 shadow-[var(--shadow-card)]"
          >
            <div className="flex items-start justify-between gap-4 border-b border-rule pb-3">
              <h2 className="cb-head text-xl text-ink">Mover {movingGame.title}</h2>
              <button
                type="button"
                aria-label="Fechar"
                onClick={() => setMovingGame(null)}
                className="cb-btn cb-btn-sm cb-btn-ghost"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            {candidateMoveDrives.length === 0 ? (
              <p className="text-sm text-warn">
                Conecte e monte um segundo SSD para mover este jogo via rsync.
              </p>
            ) : (
              <>
                <div className="space-y-1.5">
                  <label htmlFor="move-target" className="cb-label block">
                    SSD de destino
                  </label>
                  <select
                    id="move-target"
                    value={moveTargetDriveId}
                    onChange={(e) => setMoveTargetDriveId(e.target.value)}
                    className="cb-input w-full"
                  >
                    {candidateMoveDrives.map((d) => (
                      <option key={d.id} value={d.id}>
                        {d.nickname} ({d.bay_code})
                      </option>
                    ))}
                  </select>
                  {movingGame.source === "steam" && (
                    <p className="text-xs text-muted leading-relaxed pt-1">
                      Jogos da Steam são movidos para SteamLibrary/steamapps com manifesto,
                      compatdata (em ext4/Btrfs) e libraryfolders.vdf atualizados automaticamente.
                      A Steam será fechada brevemente durante a troca.
                    </p>
                  )}
                </div>
                <label className="flex items-center gap-2.5 text-sm text-ink-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={deleteSource}
                    onChange={(e) => setDeleteSource(e.target.checked)}
                    className="accent-[var(--color-accent)]"
                  />
                  Remover cópia original após o rsync concluir
                </label>
                <div className="flex justify-end gap-2 pt-2 border-t border-rule">
                  <button
                    type="button"
                    onClick={() => setMovingGame(null)}
                    className="cb-btn cb-btn-secondary"
                  >
                    Cancelar
                  </button>
                  <button
                    type="button"
                    onClick={handleConfirmMove}
                    className="cb-btn cb-btn-primary"
                  >
                    Iniciar migração
                  </button>
                </div>
              </>
            )}
          </div>
        </div>
      )}

      {archivingGame && (
        <div
          className="fixed inset-0 z-40 flex items-center justify-center bg-overlay p-4"
          onClick={() => setArchivingGame(null)}
        >
          <div
            onClick={(e) => e.stopPropagation()}
            className="cb-modal-enter cb-modal-panel w-full max-w-md bg-paper-2 p-6 space-y-5 shadow-[var(--shadow-card)]"
          >
            <div className="flex items-start justify-between gap-4 border-b border-rule pb-3">
              <h2 className="cb-head text-xl text-ink">Arquivar {archivingGame.title} no NAS</h2>
              <button
                type="button"
                aria-label="Fechar"
                onClick={() => setArchivingGame(null)}
                className="cb-btn cb-btn-sm cb-btn-ghost"
              >
                <X className="w-4 h-4" />
              </button>
            </div>
            <p className="text-xs text-muted leading-relaxed">
              Transmissão direta via tar + zstd para o Homelab NAS: não usa /tmp nem espaço temporário no SSD.
            </p>
            <label className="flex items-center gap-2.5 text-sm text-ink-2 cursor-pointer">
              <input
                type="checkbox"
                checked={archiveDeleteLocal}
                onChange={(e) => setArchiveDeleteLocal(e.target.checked)}
                className="accent-[var(--color-accent)]"
              />
              Apagar cópia local do SSD após confirmar no NAS
            </label>
            <div className="flex justify-end gap-2 pt-2 border-t border-rule">
              <button
                type="button"
                onClick={() => setArchivingGame(null)}
                className="cb-btn cb-btn-secondary"
              >
                Cancelar
              </button>
              <button
                type="button"
                onClick={handleConfirmArchive}
                className="cb-btn cb-btn-primary"
              >
                Iniciar arquivamento
              </button>
            </div>
          </div>
        </div>
      )}

      {showTripModal && state && (
        <TripPlannerModal games={state.games} onClose={() => setShowTripModal(false)} />
      )}
      {showLabelModal && state && (
        <LabelPrinterModal drives={state.drives} onClose={() => setShowLabelModal(false)} />
      )}

      {toast && (
        <div
          role="status"
          className={`cb-toast-enter fixed bottom-6 right-6 z-50 max-w-md px-4 py-3 bg-paper-3 border-l-2 shadow-[var(--shadow-card)] text-sm text-ink ${
            toast.kind === "error"
              ? "border-danger"
              : toast.kind === "warn"
              ? "border-warn"
              : "border-accent"
          }`}
        >
          {toast.msg}
        </div>
      )}
    </div>
  );
}
