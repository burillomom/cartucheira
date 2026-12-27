import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AppStateSnapshot, Diagnostic, Game, SteamSyncResult } from "../types";
import { sourceLabel } from "../utils/format";

interface Props {
  diagnostics: Diagnostic[];
  games: Game[];
  steamRunning: boolean;
  onUpdatedState: (snap: AppStateSnapshot) => void;
  onShowToast: (msg: string, kind?: "ok" | "warn" | "error") => void;
}

export function DiagnosticsSteamView({
  diagnostics,
  games,
  steamRunning,
  onUpdatedState,
  onShowToast,
}: Props) {
  const [fixingId, setFixingId] = useState<string | null>(null);
  const [syncing, setSyncing] = useState(false);
  const [applyingNvidia, setApplyingNvidia] = useState(false);
  const [addSelf, setAddSelf] = useState(true);
  const [tagByDrive, setTagByDrive] = useState(true);
  const [useGate, setUseGate] = useState(true);
  const [selectedIds, setSelectedIds] = useState<Record<string, boolean>>({});

  const syncableGames = games.filter((g) => g.source !== "steam");

  const handleFix = async (diag: Diagnostic) => {
    if (!diag.fix_action) return;
    setFixingId(diag.id);
    try {
      const [msg, snap] = await invoke<[string, AppStateSnapshot]>("cmd_apply_diagnostic_fix", {
        fixAction: diag.fix_action,
      });
      onUpdatedState(snap);
      onShowToast(msg, "ok");
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setFixingId(null);
    }
  };

  const handleSync = async () => {
    const ids = Object.entries(selectedIds)
      .filter(([, v]) => v)
      .map(([k]) => k);
    setSyncing(true);
    try {
      const res = await invoke<SteamSyncResult>("cmd_sync_to_steam", {
        gameIds: ids,
        addCartridgebay: addSelf,
        tagByDrive,
        useGate,
      });
      onShowToast(res.message, res.steam_running ? "warn" : "ok");
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setSyncing(false);
    }
  };

  const handleApplyNvidiaProfile = async () => {
    setApplyingNvidia(true);
    try {
      const res = await invoke<SteamSyncResult>("cmd_apply_steam_nvidia_profile");
      onShowToast(res.message, res.steam_running ? "warn" : "ok");
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setApplyingNvidia(false);
    }
  };

  const selectAllUnsynced = () => {
    const next: Record<string, boolean> = {};
    syncableGames.forEach((g) => {
      next[g.id] = true;
    });
    setSelectedIds(next);
  };

  return (
    <div className="space-y-10">
      <div className="flex flex-wrap items-end justify-between gap-4 border-b border-rule pb-5">
        <div>
          <h1 className="cb-head text-3xl text-ink">Steam e saúde</h1>
          <p className="text-sm text-muted mt-1.5">
            Nenhuma alteração é automática. Toda correção cria backup datado do shortcuts.vdf.
          </p>
        </div>
        <span className="text-sm text-muted cb-num">
          {diagnostics.length} {diagnostics.length === 1 ? "alerta" : "alertas"}
        </span>
      </div>

      {/* Diagnostics list parted by hairlines */}
      <section aria-label="Diagnósticos">
        {diagnostics.length === 0 ? (
          <p className="text-sm text-ok py-6 border-b border-rule">
            Nenhum caminho quebrado ou gargalo detectado.
          </p>
        ) : (
          <div className="divide-y divide-rule border-b border-rule">
            {diagnostics.map((d) => {
              const borderClass =
                d.severity === "critical"
                  ? "border-l-2 border-danger"
                  : d.severity === "warning"
                  ? "border-l-2 border-warn"
                  : "border-l-2 border-accent-2";
              const labelClass =
                d.severity === "critical"
                  ? "text-danger"
                  : d.severity === "warning"
                  ? "text-warn"
                  : "text-muted";
              const sevWord =
                d.severity === "critical"
                  ? "Crítico"
                  : d.severity === "warning"
                  ? "Aviso"
                  : "Sugestão";

              return (
                <div
                  key={d.id}
                  className={`flex flex-wrap items-center justify-between gap-4 py-4 pl-4 ${borderClass}`}
                >
                  <div className="max-w-3xl space-y-1">
                    <div className="flex items-baseline gap-2.5">
                      <span className={`text-xs font-medium ${labelClass}`}>{sevWord}</span>
                      <h2 className="text-sm font-medium text-ink">{d.title}</h2>
                    </div>
                    <p className="text-xs text-muted leading-relaxed">{d.description}</p>
                  </div>
                  {d.can_auto_fix && d.fix_action && (
                    <button
                      type="button"
                      onClick={() => handleFix(d)}
                      disabled={fixingId === d.id}
                      className="cb-btn cb-btn-sm cb-btn-secondary shrink-0"
                    >
                      {fixingId === d.id ? "Corrigindo…" : d.fix_label || "Corrigir"}
                    </button>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </section>

      {/* Default NVIDIA + GameMode profile for Steam */}
      <section className="flex flex-wrap items-center justify-between gap-4 border-b border-rule pb-6">
        <div className="max-w-3xl space-y-1.5">
          <h2 className="cb-head text-2xl text-ink">Perfil padrão NVIDIA + GameMode (Steam)</h2>
          <p className="text-sm text-muted leading-relaxed">
            Aplica o perfil NVIDIA Prime (offload dedicado, filtro VKD3D/DXVK, NVAPI e cache de shader de 10 GB)
            globalmente via ~/.local/bin/steam-nvidia, grava gamemoderun em localconfig.vdf e shortcuts.vdf
            e adiciona -culture=&quot;pt-BR&quot; automaticamente apenas em jogos Unreal Engine.
          </p>
        </div>
        <button
          type="button"
          onClick={handleApplyNvidiaProfile}
          disabled={applyingNvidia}
          className="cb-btn cb-btn-primary shrink-0"
        >
          {applyingNvidia ? "Aplicando…" : "Aplicar perfil NVIDIA na Steam"}
        </button>
      </section>

      {/* Steam Console Mode Sync */}
      <section className="space-y-5">
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h2 className="cb-head text-2xl text-ink">Sincronizar com Steam Console Mode</h2>
            <p className="text-sm text-muted mt-1">
              Envie jogos do Heroic, Hydra e Switch para a Steam com coleções por drive.
            </p>
          </div>
          <span className={`text-xs ${steamRunning ? "text-warn" : "text-ok"}`}>
            {steamRunning ? "Steam aberta (feche para sincronizar)" : "Steam fechada"}
          </span>
        </div>

        <div className="flex flex-wrap items-center gap-6 text-sm text-ink-2">
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={tagByDrive}
              onChange={(e) => setTagByDrive(e.target.checked)}
              className="accent-[var(--color-accent)]"
            />
            Criar coleções por SSD
          </label>
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={useGate}
              onChange={(e) => setUseGate(e.target.checked)}
              className="accent-[var(--color-accent)]"
            />
            Avisar qual SSD plugar (cartucheira-gate)
          </label>
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={addSelf}
              onChange={(e) => setAddSelf(e.target.checked)}
              className="accent-[var(--color-accent)]"
            />
            Adicionar Cartucheira na Steam
          </label>
          <button
            type="button"
            onClick={selectAllUnsynced}
            className="cb-btn cb-btn-sm cb-btn-ghost ml-auto"
          >
            Selecionar todos ({syncableGames.length})
          </button>
        </div>

        <div className="overflow-x-auto max-h-80 overflow-y-auto border-t border-b border-rule">
          <table className="cb-table">
            <thead>
              <tr>
                <th className="w-10">Sel.</th>
                <th>Jogo</th>
                <th>Fonte</th>
                <th>Drive</th>
                <th className="text-right">Status</th>
              </tr>
            </thead>
            <tbody>
              {syncableGames.map((g) => (
                <tr key={g.id}>
                  <td>
                    <input
                      type="checkbox"
                      aria-label={`Selecionar ${g.title}`}
                      checked={!!selectedIds[g.id]}
                      onChange={(e) =>
                        setSelectedIds((prev) => ({ ...prev, [g.id]: e.target.checked }))
                      }
                      className="accent-[var(--color-accent)]"
                    />
                  </td>
                  <td className="font-medium text-ink">{g.title}</td>
                  <td className="text-muted">{sourceLabel(g.source)}</td>
                  <td className="text-muted cb-num">{g.drive_bay_code || "EXT"}</td>
                  <td className={`text-right text-xs ${g.synced_to_steam ? "text-ok" : "text-muted"}`}>
                    {g.synced_to_steam ? "Na Steam" : "Pendente"}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>

        <div className="flex flex-wrap justify-end gap-2">
          <button
            type="button"
            onClick={() => invoke("cmd_open_steam_bigpicture")}
            className="cb-btn cb-btn-secondary"
          >
            Abrir Steam Console
          </button>
          <button
            type="button"
            onClick={handleSync}
            disabled={syncing}
            className="cb-btn cb-btn-primary"
          >
            {syncing ? "Sincronizando…" : "Sincronizar shortcuts.vdf"}
          </button>
        </div>
      </section>
    </div>
  );
}
