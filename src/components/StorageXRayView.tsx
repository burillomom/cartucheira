import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { RefreshCw } from "lucide-react";
import type { Drive, Game, MoveProgress, StorageXRayReport } from "../types";
import { formatBytes } from "../utils/format";

interface Props {
  games: Game[];
  drives: Drive[];
  moveProgress: MoveProgress | null;
  onOpenMoveModal: (game: Game) => void;
  onShowToast: (msg: string, kind?: "ok" | "warn" | "error") => void;
}

export function StorageXRayView({
  games,
  drives,
  moveProgress,
  onOpenMoveModal,
  onShowToast,
}: Props) {
  const [report, setReport] = useState<StorageXRayReport | null>(null);
  const [loading, setLoading] = useState(true);

  const load = async () => {
    setLoading(true);
    try {
      const r = await invoke<StorageXRayReport>("cmd_get_storage_xray");
      setReport(r);
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    load();
  }, []);

  const handleClean = async (path: string, title: string) => {
    try {
      const msg = await invoke<string>("cmd_clean_shader_cache", { path });
      onShowToast(`${title}: ${msg}`, "ok");
      load();
    } catch (e) {
      onShowToast(String(e), "error");
    }
  };

  const handleOpenFolder = async (path: string) => {
    try {
      await invoke("cmd_open_in_dolphin", { path });
    } catch (e) {
      onShowToast(String(e), "error");
    }
  };

  const heavyOnSata = games.filter(
    (g) => g.platform === "pc" && g.size_bytes >= 35 * 1024 ** 3 && g.drive_type === "sata"
  );
  const totalHidden =
    (report?.total_compat_bytes || 0) +
    (report?.total_shader_bytes || 0) +
    (report?.total_hydra_prefix_bytes || 0);

  return (
    <div className="space-y-10">
      <div className="flex flex-wrap items-end justify-between gap-4 border-b border-rule pb-5">
        <div>
          <h1 className="cb-head text-3xl text-ink">Armazenamento</h1>
          <p className="text-sm text-muted mt-1.5">
            Espaço ocupado por prefixos Proton, cache de shaders e Hydra no SSD interno.
          </p>
        </div>
        <button
          type="button"
          onClick={load}
          className="cb-btn cb-btn-sm cb-btn-secondary"
        >
          <RefreshCw className={`w-3.5 h-3.5 ${loading ? "animate-spin" : ""}`} />
          Atualizar
        </button>
      </div>

      {moveProgress && (
        <div className="bg-paper-2 p-4 border-l-2 border-accent space-y-2">
          <div className="flex items-baseline justify-between gap-4 text-sm">
            <span className="font-medium text-ink">
              Movendo {moveProgress.game_title}: {moveProgress.message}
            </span>
            <span className="text-xs text-muted cb-num whitespace-nowrap">
              {moveProgress.percent.toFixed(0)}% {moveProgress.speed} ETA {moveProgress.eta}
            </span>
          </div>
          <div className="cb-meter">
            <div
              className="cb-meter-fill"
              style={{ transform: `scaleX(${Math.min(1, moveProgress.percent / 100)})` }}
            />
          </div>
        </div>
      )}

      {/* Midnight display-cut statement figures parted by hairlines */}
      <div className="grid grid-cols-2 lg:grid-cols-4 border-t border-b border-rule">
        <div className="py-6 pr-6">
          <div className="cb-fig text-3xl text-ink">{formatBytes(totalHidden)}</div>
          <div className="text-xs text-muted mt-2">Impacto interno total</div>
        </div>
        <div className="py-6 px-6 border-l border-rule">
          <div className="cb-fig text-3xl text-ink">{formatBytes(report?.total_compat_bytes || 0)}</div>
          <div className="text-xs text-muted mt-2">Steam compatdata</div>
        </div>
        <div className="py-6 px-6 lg:border-l border-t lg:border-t-0 border-rule">
          <div className="cb-fig text-3xl text-accent">{formatBytes(report?.total_shader_bytes || 0)}</div>
          <div className="text-xs text-muted mt-2">Cache de shaders</div>
        </div>
        <div className="py-6 pl-6 border-l border-t lg:border-t-0 border-rule">
          <div className="cb-fig text-3xl text-ink">{formatBytes(report?.total_hydra_prefix_bytes || 0)}</div>
          <div className="text-xs text-muted mt-2">Prefixos Hydra</div>
        </div>
      </div>

      {/* Placement advisor */}
      <section className="space-y-4">
        <div className="flex items-baseline justify-between gap-4">
          <h2 className="cb-head text-xl text-ink">Posicionamento SATA e NVMe</h2>
          <span className="text-xs text-muted cb-num">
            {drives.filter((d) => d.drive_type === "nvme").length} NVMe,{" "}
            {drives.filter((d) => d.drive_type === "sata").length} SATA
          </span>
        </div>

        {heavyOnSata.length === 0 ? (
          <p className="text-sm text-muted py-4 border-t border-b border-rule">
            Nenhum jogo acima de 35 GB sinalizado em SATA. Ajuste o tipo de cada drive no Dock se necessário.
          </p>
        ) : (
          <div className="divide-y divide-rule border-t border-b border-rule">
            {heavyOnSata.slice(0, 6).map((g) => (
              <div
                key={g.id}
                className="flex flex-wrap items-center justify-between gap-4 py-3.5"
              >
                <div>
                  <p className="text-sm font-medium text-ink">
                    {g.title}{" "}
                    <span className="font-normal text-muted cb-num ml-1.5">
                      {formatBytes(g.size_bytes)}
                    </span>
                  </p>
                  <p className="text-xs text-muted mt-0.5">
                    Em {g.drive_nickname} (SATA)
                  </p>
                </div>
                <button
                  type="button"
                  disabled={!g.is_online}
                  onClick={() => onOpenMoveModal(g)}
                  className="cb-btn cb-btn-sm cb-btn-secondary"
                >
                  {g.is_online ? "Mover para NVMe" : "Offline"}
                </button>
              </div>
            ))}
          </div>
        )}
      </section>

      {/* Breakdown table */}
      <section className="space-y-3">
        <h2 className="cb-head text-xl text-ink">
          Prefixos e caches ({report?.items.length || 0})
        </h2>
        <div className="overflow-x-auto">
          <table className="cb-table">
            <thead>
              <tr>
                <th>Jogo ou runtime</th>
                <th>Tipo</th>
                <th>Drive</th>
                <th>Tamanho</th>
                <th className="text-right">Ações</th>
              </tr>
            </thead>
            <tbody>
              {(report?.items || []).map((item) => (
                <tr key={item.id}>
                  <td className="font-medium text-ink">
                    {item.game_title}
                    {item.is_runtime && (
                      <span className="ml-2 text-xs text-muted font-normal">Sistema</span>
                    )}
                  </td>
                  <td className="text-muted">
                    {item.kind === "shadercache"
                      ? "Shader cache"
                      : item.kind === "hydra_prefix"
                      ? "Prefixo Hydra"
                      : "Compatdata"}
                  </td>
                  <td className="text-muted">
                    {item.drive_nickname || (item.is_runtime ? "Interno" : "—")}
                  </td>
                  <td className="cb-num text-ink-2">{formatBytes(item.size_bytes)}</td>
                  <td className="text-right">
                    <div className="inline-flex gap-2">
                      <button
                        type="button"
                        onClick={() => handleOpenFolder(item.path)}
                        className="cb-btn cb-btn-sm cb-btn-ghost"
                      >
                        Abrir
                      </button>
                      {item.can_clean && (
                        <button
                          type="button"
                          onClick={() => handleClean(item.path, item.game_title)}
                          className="cb-btn cb-btn-sm cb-btn-danger"
                        >
                          Limpar
                        </button>
                      )}
                    </div>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}
