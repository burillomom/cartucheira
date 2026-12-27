import { useEffect, useMemo, useState } from "react";
import {
  ArrowRightLeft,
  CloudUpload,
  FolderOpen,
  Play,
  PlugZap,
  Save,
  Star,
  X,
} from "lucide-react";
import type { Drive, Game } from "../types";
import {
  formatBytes,
  formatPlaytime,
  platformLabel,
  resolveGameHeroCandidates,
  sourceLabel,
} from "../utils/format";

interface Props {
  game: Game | null;
  drives: Drive[];
  protonVersions: string[];
  onClose: () => void;
  onLaunch: (game: Game, preferSteam: boolean) => void;
  onSavePreferences: (game: Game, patch: Partial<Game>) => void;
  onOpenMoveModal: (game: Game) => void;
  onOpenFolder: (path: string) => void;
  onArchiveToNas?: (game: Game) => void;
  onSnapshotSave?: (game: Game) => void;
}

export function GameDetailDrawer({
  game,
  drives,
  protonVersions,
  onClose,
  onLaunch,
  onSavePreferences,
  onOpenMoveModal,
  onOpenFolder,
  onArchiveToNas,
  onSnapshotSave,
}: Props) {
  const [proton, setProton] = useState("");
  const [nvidia, setNvidia] = useState(true);
  const [gamemode, setGamemode] = useState(true);
  const [mangohud, setMangohud] = useState(false);
  const [gamescope, setGamescope] = useState(false);
  const [favorite, setFavorite] = useState(false);
  const [opts, setOpts] = useState("");
  const [heroIdx, setHeroIdx] = useState(0);

  const heroCandidates = useMemo(
    () => (game ? resolveGameHeroCandidates(game) : []),
    [game?.id, game?.local_hero_path, game?.hero_url, game?.local_cover_path, game?.cover_url]
  );

  useEffect(() => {
    if (game) {
      setProton(game.proton_version || "");
      setNvidia(game.use_nvidia_offload);
      setGamemode(game.use_gamemode);
      setMangohud(game.use_mangohud);
      setGamescope(game.use_gamescope);
      setFavorite(game.is_favorite);
      setOpts(game.launch_options || "");
      setHeroIdx(0);
    }
  }, [game]);

  if (!game) return null;

  const hero = heroCandidates[heroIdx];
  const drive = drives.find((d) => d.id === game.drive_id);

  return (
    <div
      className="fixed inset-0 z-40 flex justify-end bg-overlay"
      onClick={onClose}
    >
      <aside
        aria-label={`Detalhes de ${game.title}`}
        onClick={(e) => e.stopPropagation()}
        className="cb-drawer-enter w-full max-w-[480px] h-full bg-paper-2 border-l border-rule shadow-[var(--shadow-card)] flex flex-col overflow-y-auto"
      >
        {/* Square hero banner */}
        <div className="relative h-52 shrink-0 bg-paper-3 overflow-hidden">
          {hero && (
            <img
              src={hero}
              alt=""
              width={480}
              height={208}
              decoding="async"
              onError={() => setHeroIdx((n) => n + 1)}
              className="w-full h-full object-cover"
            />
          )}
          <div className="absolute inset-0 bg-gradient-to-t from-paper-2 via-paper-2/50 to-transparent" />
          <button
            type="button"
            aria-label="Fechar detalhes"
            onClick={onClose}
            className="cb-btn cb-btn-sm absolute top-3 right-3 bg-paper/80 text-ink hover:bg-paper"
          >
            <X className="w-4 h-4" />
          </button>

          <div className="absolute bottom-4 left-6 right-6">
            <div className="flex items-center gap-3 text-xs text-ink-2 mb-1.5">
              <span>{game.source === "emulator" ? platformLabel(game.platform) : sourceLabel(game.source)}</span>
              {game.synced_to_steam && <span className="text-muted">Na Steam</span>}
            </div>
            <h2 className="cb-head text-2xl text-ink leading-tight">{game.title}</h2>
          </div>
        </div>

        <div className="p-6 space-y-6 flex-1">
          {game.stale_mount_path && (
            <div className="border-l-2 border-danger pl-3 py-1 text-sm">
              <p className="font-medium text-danger">Atalho Steam com UUID duplicado</p>
              <p className="text-xs text-muted mt-0.5 break-all">{game.stale_mount_path}</p>
              <p className="text-xs text-ink-2 mt-1">Corrija em um clique na aba Steam.</p>
            </div>
          )}

          {/* Primary launch row */}
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => onLaunch(game, true)}
              className={`cb-btn flex-1 whitespace-nowrap ${
                game.is_online ? "cb-btn-primary" : "cb-btn-secondary"
              }`}
            >
              {game.is_online ? (
                <>
                  <Play className="w-4 h-4 fill-current" /> Jogar
                </>
              ) : (
                <>
                  <PlugZap className="w-4 h-4" /> Aguardar SSD
                </>
              )}
            </button>
            <button
              type="button"
              aria-label={favorite ? "Remover dos favoritos" : "Adicionar aos favoritos"}
              aria-pressed={favorite}
              onClick={() => {
                const next = !favorite;
                setFavorite(next);
                onSavePreferences(game, {
                  proton_version: proton || null,
                  use_nvidia_offload: nvidia,
                  use_gamemode: gamemode,
                  use_mangohud: mangohud,
                  use_gamescope: gamescope,
                  is_favorite: next,
                  launch_options: opts || null,
                });
              }}
              className={`cb-btn ${favorite ? "cb-btn-primary" : "cb-btn-secondary"}`}
            >
              <Star className={`w-4 h-4 ${favorite ? "fill-current" : ""}`} />
            </button>
          </div>

          {game.source !== "steam" && game.synced_to_steam && game.is_online && (
            <button
              type="button"
              onClick={() => onLaunch(game, false)}
              className="cb-btn cb-btn-secondary w-full"
            >
              Abrir fora da Steam
            </button>
          )}

          {/* Clean definition list separated by hairlines (zero nested card) */}
          <dl className="divide-y divide-rule border-t border-b border-rule text-sm">
            <div className="py-2.5 flex items-baseline justify-between gap-4">
              <dt className="text-muted">Drive</dt>
              <dd className="text-ink font-medium text-right">
                {drive?.nickname || game.drive_nickname || game.drive_id}{" "}
                <span className={`font-normal ml-2 ${game.is_online ? "text-ok" : "text-muted"}`}>
                  {game.is_online ? "Conectado" : "Offline"}
                </span>
              </dd>
            </div>
            <div className="py-2.5 flex items-baseline justify-between gap-4">
              <dt className="text-muted">Tamanho</dt>
              <dd className="text-ink cb-num">{formatBytes(game.size_bytes)}</dd>
            </div>
            <div className="py-2.5 flex items-baseline justify-between gap-4">
              <dt className="text-muted">Tempo jogado</dt>
              <dd className="text-ink cb-num">{formatPlaytime(game.playtime_minutes)}</dd>
            </div>
            {game.install_path && (
              <div className="py-2.5 space-y-1">
                <dt className="text-muted">Caminho</dt>
                <dd className="text-xs text-ink-2 break-all">{game.install_path}</dd>
              </div>
            )}
          </dl>

          {/* Storage & homelab actions */}
          <div className="grid grid-cols-2 gap-2">
            {game.is_online && game.install_path && (
              <>
                <button
                  type="button"
                  onClick={() => onOpenFolder(game.install_path!)}
                  className="cb-btn cb-btn-sm cb-btn-secondary"
                >
                  <FolderOpen className="w-3.5 h-3.5" /> Abrir pasta
                </button>
                <button
                  type="button"
                  onClick={() => onOpenMoveModal(game)}
                  className="cb-btn cb-btn-sm cb-btn-secondary"
                >
                  <ArrowRightLeft className="w-3.5 h-3.5" /> Mover SSD
                </button>
                {onArchiveToNas && (
                  <button
                    type="button"
                    onClick={() => onArchiveToNas(game)}
                    className="cb-btn cb-btn-sm cb-btn-secondary col-span-2"
                  >
                    <CloudUpload className="w-3.5 h-3.5" /> Arquivar no NAS
                  </button>
                )}
              </>
            )}
            {onSnapshotSave && (
              <button
                type="button"
                onClick={() => onSnapshotSave(game)}
                className="cb-btn cb-btn-sm cb-btn-secondary col-span-2"
              >
                <Save className="w-3.5 h-3.5" /> Snapshot de save
              </button>
            )}
          </div>

          {/* Proton & Fedora runtime settings */}
          {game.platform === "pc" && (
            <div className="pt-5 border-t border-rule space-y-4">
              <h3 className="text-sm font-medium text-ink">Proton e execução</h3>

              <div className="space-y-1.5">
                <label htmlFor="game-proton" className="cb-label block">
                  Versão do Proton
                </label>
                <select
                  id="game-proton"
                  value={proton}
                  onChange={(e) => setProton(e.target.value)}
                  className="cb-input w-full"
                >
                  <option value="">
                    {(() => {
                      const latestGe = protonVersions.find((v) => v.startsWith("GE-Proton"));
                      return latestGe
                        ? `GE-Proton mais recente (automático — ${latestGe})`
                        : "Padrão do launcher";
                    })()}
                  </option>
                  {protonVersions.map((pv) => (
                    <option key={pv} value={pv}>
                      {pv}
                    </option>
                  ))}
                </select>
              </div>

              <div className="grid grid-cols-2 gap-1.5">
                {[
                  { label: "NVIDIA Optimus", val: nvidia, set: setNvidia },
                  { label: "GameMode", val: gamemode, set: setGamemode },
                  { label: "MangoHud", val: mangohud, set: setMangohud },
                  { label: "Gamescope", val: gamescope, set: setGamescope },
                ].map((t) => (
                  <button
                    key={t.label}
                    type="button"
                    aria-pressed={t.val}
                    onClick={() => t.set(!t.val)}
                    className={`cb-btn cb-btn-sm justify-start ${
                      t.val ? "bg-ink text-paper hover:bg-ink-2" : "cb-btn-secondary text-muted"
                    }`}
                  >
                    {t.label}
                  </button>
                ))}
              </div>

              <div className="space-y-1.5">
                <label htmlFor="game-opts" className="cb-label block">
                  Opções extras de lançamento
                </label>
                <input
                  id="game-opts"
                  value={opts}
                  onChange={(e) => setOpts(e.target.value)}
                  placeholder="ex: --launcher-skip"
                  className="cb-input w-full"
                />
              </div>

              <button
                type="button"
                onClick={() =>
                  onSavePreferences(game, {
                    proton_version: proton || null,
                    use_nvidia_offload: nvidia,
                    use_gamemode: gamemode,
                    use_mangohud: mangohud,
                    use_gamescope: gamescope,
                    is_favorite: favorite,
                    launch_options: opts || null,
                  })
                }
                className="cb-btn cb-btn-secondary w-full"
              >
                Salvar configurações
              </button>
            </div>
          )}
        </div>
      </aside>
    </div>
  );
}
