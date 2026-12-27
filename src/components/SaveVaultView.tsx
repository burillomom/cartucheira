import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { RefreshCw } from "lucide-react";
import type {
  ColdStorageReport,
  ColdTransferProgress,
  Drive,
  HomelabServerConfig,
  HomelabServerHealth,
  HomelabTestResult,
  RemoteQueueItem,
  SaveSnapshot,
  SaveVaultStatus,
  SnapshotUploadResult,
} from "../types";
import { formatBytes, formatRelativeDate } from "../utils/format";

interface Props {
  drives: Drive[];
  homelabHealth: HomelabServerHealth | null;
  pendingQueue: RemoteQueueItem[];
  coldProgress: ColdTransferProgress | null;
  onRefreshHomelab: () => Promise<HomelabServerHealth | null>;
  onRefreshLibrary: () => void;
  onShowToast: (msg: string, kind?: "ok" | "warn" | "error") => void;
}

export function SaveVaultView({
  drives,
  homelabHealth,
  pendingQueue,
  coldProgress,
  onRefreshHomelab,
  onRefreshLibrary,
  onShowToast,
}: Props) {
  const [status, setStatus] = useState<SaveVaultStatus | null>(null);
  const [srvCfg, setSrvCfg] = useState<HomelabServerConfig>({
    enabled: true,
    server_url: "http://homelab.local:8770",
    token: "",
    auto_sync_catalog: true,
    auto_backup_on_exit: true,
  });
  const [snapshots, setSnapshots] = useState<SaveSnapshot[]>([]);
  const [cold, setCold] = useState<ColdStorageReport | null>(null);
  const [snapSource, setSnapSource] = useState<"vault" | "ryujinx">("vault");
  const [snapNote, setSnapNote] = useState("");
  const [restoreTargetByArch, setRestoreTargetByArch] = useState<Record<string, string>>({});
  const [showDeployHelp, setShowDeployHelp] = useState(false);

  const [mode, setMode] = useState("ssh");
  const [nasPath, setNasPath] = useState("/mnt/nas/cartucheira/saves");
  const [sshTarget, setSshTarget] = useState("user@homelab");
  const [sshPath, setSshPath] = useState("~/cartucheira-saves");
  const [busy, setBusy] = useState<string | null>(null);
  const [testRes, setTestRes] = useState<HomelabTestResult | null>(null);

  const onlineDrives = drives.filter((d) => d.is_online && (d.is_mounted || d.is_internal));

  const loadAll = async () => {
    try {
      const [s, cfg] = await Promise.all([
        invoke<SaveVaultStatus>("cmd_get_save_status"),
        invoke<HomelabServerConfig>("cmd_get_homelab_config"),
      ]);
      setStatus(s);
      setMode(s.homelab_mode);
      setNasPath(s.homelab_nas_path);
      setSshTarget(s.homelab_ssh_target);
      setSshPath(s.homelab_ssh_path);
      setSrvCfg(cfg);

      const h = await onRefreshHomelab();
      if (h?.online) {
        const [snaps, coldRep] = await Promise.all([
          invoke<SaveSnapshot[]>("cmd_list_save_snapshots", { gameId: null }),
          invoke<ColdStorageReport>("cmd_list_cold_archives"),
        ]);
        setSnapshots(snaps);
        setCold(coldRep);
      }
    } catch (e) {
      onShowToast(String(e), "error");
    }
  };

  useEffect(() => {
    loadAll();
  }, []);

  const handleSaveServerCfg = async () => {
    setBusy("srv-save");
    try {
      await invoke("cmd_save_homelab_config", { config: srvCfg });
      await loadAll();
      onShowToast("Configuração do homelab salva.", "ok");
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const handlePushCatalog = async () => {
    setBusy("push-cat");
    try {
      await invoke("cmd_save_homelab_config", { config: srvCfg });
      const msg = await invoke<string>("cmd_push_catalog_homelab");
      onShowToast(msg, "ok");
      await loadAll();
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const handleUploadSnapshot = async () => {
    setBusy("snap-up");
    try {
      const res = await invoke<SnapshotUploadResult>("cmd_upload_save_snapshot", {
        gameId: snapSource === "ryujinx" ? "emulator:ryujinx" : "vault:all",
        gameTitle:
          snapSource === "ryujinx"
            ? "Nintendo Switch (Ryujinx)"
            : "Cofre completo (PC e Switch)",
        source: snapSource,
        note: snapNote.trim() || "Snapshot manual",
      });
      setSnapNote("");
      onShowToast(
        res.deduplicated
          ? "Sem mudanças desde o último snapshot."
          : "Novo snapshot salvo no homelab.",
        "ok"
      );
      await loadAll();
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const handleRestoreSnapshot = async (snap: SaveSnapshot) => {
    setBusy(`restore-${snap.id}`);
    try {
      const msg = await invoke<string>("cmd_restore_save_snapshot", {
        snapshotId: snap.id,
        source: snap.source,
      });
      onShowToast(msg, "ok");
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const handleDeleteSnapshot = async (snap: SaveSnapshot) => {
    try {
      await invoke("cmd_delete_save_snapshot", { snapshotId: snap.id });
      setSnapshots((prev) => prev.filter((x) => x.id !== snap.id));
      onShowToast("Snapshot removido.", "ok");
    } catch (e) {
      onShowToast(String(e), "error");
    }
  };

  const handleRestoreCold = async (archId: string) => {
    const targetId = restoreTargetByArch[archId] || onlineDrives[0]?.id || "internal";
    setBusy(`cold-rest-${archId}`);
    try {
      const msg = await invoke<string>("cmd_restore_game_homelab", {
        archiveId: archId,
        targetDriveId: targetId,
      });
      onShowToast(msg, "ok");
      onRefreshLibrary();
      await loadAll();
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const handleDeleteCold = async (archId: string) => {
    try {
      await invoke("cmd_delete_cold_archive", { archiveId: archId });
      onShowToast("Arquivo removido do NAS.", "ok");
      await loadAll();
    } catch (e) {
      onShowToast(String(e), "error");
    }
  };

  const handleRunQueueItem = async (item: RemoteQueueItem) => {
    setBusy(`q-${item.id}`);
    try {
      const payload = JSON.parse(item.payload_json || "{}");
      if (item.action_type === "restore_cold_archive") {
        const msg = await invoke<string>("cmd_restore_game_homelab", {
          archiveId: payload.archive_id,
          targetDriveId: payload.target_drive_id || onlineDrives[0]?.id || "internal",
        });
        await invoke("cmd_ack_remote_queue", { id: item.id, status: "done", resultMessage: msg });
        onShowToast(msg, "ok");
        onRefreshLibrary();
      } else if (item.action_type === "run_save_backup") {
        await invoke("cmd_upload_save_snapshot", {
          gameId: "vault:all",
          gameTitle: "Cofre completo (PC e Switch)",
          source: "vault",
          note: "Solicitado pelo celular",
        });
        await invoke("cmd_ack_remote_queue", {
          id: item.id,
          status: "done",
          resultMessage: "Backup concluído",
        });
        onShowToast("Backup remoto concluído.", "ok");
      }
      await loadAll();
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const handleDismissQueueItem = async (id: string) => {
    try {
      await invoke("cmd_ack_remote_queue", {
        id,
        status: "dismissed",
        resultMessage: "Dispensado no PC",
      });
      await onRefreshHomelab();
    } catch (e) {
      onShowToast(String(e), "error");
    }
  };

  const handleLocalBackup = async () => {
    setBusy("local");
    try {
      const msg = await invoke<string>("cmd_run_local_backup");
      onShowToast(msg, "ok");
      loadAll();
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const handleTestClassic = async () => {
    setBusy("test");
    try {
      await invoke("cmd_save_settings", {
        settings: {
          homelab_mode: mode,
          homelab_nas_path: nasPath,
          homelab_ssh_target: sshTarget,
          homelab_ssh_path: sshPath,
        },
      });
      const res = await invoke<HomelabTestResult>("cmd_test_homelab", { mode, nasPath, sshTarget });
      setTestRes(res);
      onShowToast(res.message, res.ok ? "ok" : "warn");
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const handleSyncClassic = async () => {
    setBusy("sync");
    try {
      const res = await invoke<HomelabTestResult>("cmd_sync_homelab");
      setTestRes(res);
      onShowToast(res.message, res.ok ? "ok" : "warn");
      loadAll();
    } catch (e) {
      onShowToast(String(e), "error");
    } finally {
      setBusy(null);
    }
  };

  const diskTotal = cold?.disk_total_bytes || homelabHealth?.disk_total_bytes || 0;
  const diskUsed = cold?.disk_used_bytes || homelabHealth?.disk_used_bytes || 0;
  const diskFree = cold?.disk_free_bytes || homelabHealth?.disk_free_bytes || 0;
  const diskRatio = diskTotal > 0 ? Math.min(1, diskUsed / diskTotal) : 0;

  return (
    <div className="space-y-10">
      <div className="flex flex-wrap items-end justify-between gap-4 border-b border-rule pb-5">
        <div>
          <h1 className="cb-head text-3xl text-ink">Homelab</h1>
          <p className="text-sm text-muted mt-1.5">
            Snapshots versionados, arquivo frio no NAS / Homelab e fila remota.
          </p>
        </div>
        <button
          type="button"
          onClick={loadAll}
          className="cb-btn cb-btn-sm cb-btn-secondary"
        >
          <RefreshCw className="w-3.5 h-3.5" /> Atualizar
        </button>
      </div>

      {coldProgress && (
        <div className="bg-paper-2 p-4 border-l-2 border-accent space-y-2">
          <div className="flex items-baseline justify-between gap-4 text-sm">
            <span className="text-ink font-medium">
              {coldProgress.direction === "archive" ? "Arquivando" : "Restaurando"}{" "}
              {coldProgress.title}: {coldProgress.message}
            </span>
            <span className="text-xs text-muted cb-num whitespace-nowrap">
              {coldProgress.percent.toFixed(0)}%
              {coldProgress.speed_mbps > 0 ? ` ${coldProgress.speed_mbps.toFixed(1)} MB/s` : ""}
            </span>
          </div>
          <div className="cb-meter">
            <div
              className="cb-meter-fill"
              style={{ transform: `scaleX(${Math.min(1, coldProgress.percent / 100)})` }}
            />
          </div>
        </div>
      )}

      {pendingQueue.length > 0 && (
        <section className="border-l-2 border-accent pl-4 space-y-3">
          <h2 className="text-sm font-medium text-accent">
            Fila remota do celular ({pendingQueue.length})
          </h2>
          <div className="divide-y divide-rule border-t border-b border-rule">
            {pendingQueue.map((item) => (
              <div
                key={item.id}
                className="flex flex-wrap items-center justify-between gap-3 py-3 text-sm"
              >
                <div>
                  <p className="font-medium text-ink">{item.action_type}</p>
                  <p className="text-xs text-muted mt-0.5">{item.payload_json}</p>
                </div>
                <div className="flex gap-2">
                  <button
                    type="button"
                    onClick={() => handleRunQueueItem(item)}
                    disabled={busy !== null}
                    className="cb-btn cb-btn-sm cb-btn-primary"
                  >
                    Executar
                  </button>
                  <button
                    type="button"
                    onClick={() => handleDismissQueueItem(item.id)}
                    className="cb-btn cb-btn-sm cb-btn-secondary"
                  >
                    Dispensar
                  </button>
                </div>
              </div>
            ))}
          </div>
        </section>
      )}

      {/* Section A: Homelab server */}
      <section className="space-y-5">
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h2 className="cb-head text-2xl text-ink">Servidor Homelab</h2>
            <p className="text-xs text-muted mt-1">{homelabHealth?.message || "Aguardando status."}</p>
          </div>
          {homelabHealth?.online && diskTotal > 0 ? (
            <div className="text-right">
              <div className="cb-fig text-2xl text-ink">{formatBytes(diskFree)}</div>
              <div className="text-xs text-muted mt-0.5">livres no volume NAS</div>
            </div>
          ) : (
            <span className={`text-xs ${homelabHealth?.online ? "text-ok" : "text-muted"}`}>
              {homelabHealth?.online ? "Online" : "Offline"}
            </span>
          )}
        </div>

        {homelabHealth?.online && diskTotal > 0 && (
          <div className="cb-meter">
            <div className="cb-meter-fill" style={{ transform: `scaleX(${diskRatio})` }} />
          </div>
        )}

        <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
          <div className="md:col-span-2 space-y-1.5">
            <label htmlFor="srv-url" className="cb-label block">
              URL do servidor
            </label>
            <input
              id="srv-url"
              value={srvCfg.server_url}
              onChange={(e) => setSrvCfg({ ...srvCfg, server_url: e.target.value })}
              placeholder="http://homelab.local:8770"
              className="cb-input w-full"
            />
          </div>
          <div className="space-y-1.5">
            <label htmlFor="srv-token" className="cb-label block">
              Token Bearer (opcional)
            </label>
            <input
              id="srv-token"
              type="password"
              value={srvCfg.token}
              onChange={(e) => setSrvCfg({ ...srvCfg, token: e.target.value })}
              placeholder="Opcional"
              className="cb-input w-full"
            />
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-6 text-sm text-ink-2">
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={srvCfg.auto_sync_catalog}
              onChange={(e) => setSrvCfg({ ...srvCfg, auto_sync_catalog: e.target.checked })}
              className="accent-[var(--color-accent)]"
            />
            Sincronizar catálogo ao abrir
          </label>
          <label className="flex items-center gap-2 cursor-pointer">
            <input
              type="checkbox"
              checked={srvCfg.auto_backup_on_exit}
              onChange={(e) => setSrvCfg({ ...srvCfg, auto_backup_on_exit: e.target.checked })}
              className="accent-[var(--color-accent)]"
            />
            Backup automático ao fechar jogos
          </label>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 pt-1">
          <button
            type="button"
            onClick={() => setShowDeployHelp((v) => !v)}
            className="cb-btn cb-btn-sm cb-btn-ghost"
          >
            {showDeployHelp ? "Ocultar comando de deploy" : "Ver comando de deploy"}
          </button>

          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              onClick={() => invoke("cmd_open_url", { url: srvCfg.server_url })}
              className="cb-btn cb-btn-sm cb-btn-secondary"
            >
              Abrir painel web
            </button>
            <button
              type="button"
              onClick={handlePushCatalog}
              disabled={busy !== null}
              className="cb-btn cb-btn-sm cb-btn-secondary"
            >
              Sincronizar catálogo
            </button>
            <button
              type="button"
              onClick={handleSaveServerCfg}
              disabled={busy !== null}
              className="cb-btn cb-btn-sm cb-btn-primary"
            >
              Salvar e testar
            </button>
          </div>
        </div>

        {showDeployHelp && (
          <div className="bg-paper-2 p-4 space-y-2">
            <p className="text-xs text-muted">
              No terminal, com o Tailscale SSH autenticado:
            </p>
            <pre className="text-xs text-ink font-mono overflow-x-auto m-0">
              <code>
                cd homelab && ./deploy-homelab.sh user@homelab
              </code>
            </pre>
          </div>
        )}
      </section>

      {/* Section B: Save Cloud timeline */}
      <section className="space-y-4 pt-8 border-t border-rule">
        <div>
          <h2 className="cb-head text-2xl text-ink">Snapshots de save</h2>
          <p className="text-sm text-muted mt-1">
            Deduplicação por SHA-256 em tar.zst. Antes de restaurar, uma cópia local de segurança é gravada.
          </p>
        </div>

        <div className="flex flex-wrap gap-2">
          <select
            aria-label="Origem do snapshot"
            value={snapSource}
            onChange={(e) => setSnapSource(e.target.value as "vault" | "ryujinx")}
            className="cb-input"
          >
            <option value="vault">Cofre completo (PC e Switch)</option>
            <option value="ryujinx">Apenas Switch (Ryujinx)</option>
          </select>
          <input
            value={snapNote}
            onChange={(e) => setSnapNote(e.target.value)}
            placeholder="Nota opcional"
            aria-label="Nota do snapshot"
            className="cb-input flex-1 min-w-[200px]"
          />
          <button
            type="button"
            onClick={handleUploadSnapshot}
            disabled={busy !== null || !homelabHealth?.online}
            className="cb-btn cb-btn-primary"
          >
            {busy === "snap-up" ? "Enviando…" : "Criar snapshot"}
          </button>
        </div>

        {snapshots.length === 0 ? (
          <p className="text-sm text-muted py-4 border-t border-b border-rule">
            {homelabHealth?.online
              ? "Nenhum snapshot salvo ainda."
              : "Conecte o servidor homelab para listar e restaurar snapshots."}
          </p>
        ) : (
          <div className="overflow-x-auto">
            <table className="cb-table">
              <thead>
                <tr>
                  <th>Conjunto</th>
                  <th>Nota</th>
                  <th>Data</th>
                  <th>Tamanho</th>
                  <th>Hash</th>
                  <th className="text-right">Ações</th>
                </tr>
              </thead>
              <tbody>
                {snapshots.map((s) => (
                  <tr key={s.id}>
                    <td className="font-medium text-ink">{s.game_title}</td>
                    <td className="text-muted">{s.note || "Snapshot"}</td>
                    <td className="cb-num text-muted">{formatRelativeDate(s.created_at)}</td>
                    <td className="cb-num text-ink-2">{formatBytes(s.size_bytes)}</td>
                    <td className="cb-num text-muted text-xs">{s.sha256.slice(0, 8)}</td>
                    <td className="text-right">
                      <div className="inline-flex gap-2">
                        <button
                          type="button"
                          onClick={() => handleRestoreSnapshot(s)}
                          disabled={busy !== null}
                          className="cb-btn cb-btn-sm cb-btn-secondary"
                        >
                          Restaurar
                        </button>
                        <button
                          type="button"
                          onClick={() => handleDeleteSnapshot(s)}
                          className="cb-btn cb-btn-sm cb-btn-ghost text-danger"
                        >
                          Excluir
                        </button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Section C: Cold Storage */}
      <section className="space-y-4 pt-8 border-t border-rule">
        <div>
          <h2 className="cb-head text-2xl text-ink">Cold Storage no NAS</h2>
          <p className="text-sm text-muted mt-1">
            Arquive jogos pela gaveta de detalhes para liberar espaço nos SSDs.
          </p>
        </div>

        {(cold?.archives || []).length === 0 ? (
          <p className="text-sm text-muted py-4 border-t border-b border-rule">
            {homelabHealth?.online
              ? "Nenhum jogo arquivado no NAS ainda."
              : "Servidor homelab offline."}
          </p>
        ) : (
          <div className="overflow-x-auto">
            <table className="cb-table">
              <thead>
                <tr>
                  <th>Jogo</th>
                  <th>Comprimido</th>
                  <th>Original</th>
                  <th>Destino</th>
                  <th className="text-right">Ações</th>
                </tr>
              </thead>
              <tbody>
                {cold!.archives.map((a) => (
                  <tr key={a.id}>
                    <td className="font-medium text-ink">{a.title}</td>
                    <td className="cb-num text-ink-2">{formatBytes(a.compressed_size_bytes)}</td>
                    <td className="cb-num text-muted">{formatBytes(a.original_size_bytes)}</td>
                    <td>
                      <select
                        aria-label={`Destino para ${a.title}`}
                        value={restoreTargetByArch[a.id] || onlineDrives[0]?.id || "internal"}
                        onChange={(e) =>
                          setRestoreTargetByArch((prev) => ({ ...prev, [a.id]: e.target.value }))
                        }
                        className="cb-input h-8 text-xs"
                      >
                        {onlineDrives.map((d) => (
                          <option key={d.id} value={d.id}>
                            {d.nickname}
                          </option>
                        ))}
                      </select>
                    </td>
                    <td className="text-right">
                      <div className="inline-flex gap-2">
                        <button
                          type="button"
                          onClick={() => handleRestoreCold(a.id)}
                          disabled={busy !== null || onlineDrives.length === 0}
                          className="cb-btn cb-btn-sm cb-btn-secondary"
                        >
                          Restaurar
                        </button>
                        <button
                          type="button"
                          onClick={() => handleDeleteCold(a.id)}
                          className="cb-btn cb-btn-sm cb-btn-ghost text-danger"
                        >
                          Excluir
                        </button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      {/* Section D: Local fallback & classic rsync */}
      <section className="space-y-4 pt-8 border-t border-rule">
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h2 className="cb-head text-xl text-ink">Cofre local e rsync direto</h2>
            <p className="text-xs text-muted mt-1 cb-num">
              Ludusavi: {status?.ludusavi_found ? "pronto" : "ausente"}, Ryujinx:{" "}
              {formatBytes(status?.ryujinx_saves_bytes || 0)}, cofre local:{" "}
              {formatBytes(status?.local_vault_bytes || 0)}
            </p>
          </div>
          <button
            type="button"
            onClick={handleLocalBackup}
            disabled={busy !== null}
            className="cb-btn cb-btn-sm cb-btn-secondary"
          >
            Backup local
          </button>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          <div className="flex border border-rule-2">
            <button
              type="button"
              onClick={() => setMode("ssh")}
              className={`h-9 px-3 text-xs font-medium cursor-pointer ${
                mode === "ssh" ? "bg-ink text-paper" : "text-muted hover:bg-paper-3"
              }`}
            >
              SSH
            </button>
            <button
              type="button"
              onClick={() => setMode("nas")}
              className={`h-9 px-3 text-xs font-medium cursor-pointer ${
                mode === "nas" ? "bg-ink text-paper" : "text-muted hover:bg-paper-3"
              }`}
            >
              NAS (volume montado)
            </button>
          </div>
          <input
            value={mode === "ssh" ? sshTarget : nasPath}
            aria-label="Destino rsync"
            onChange={(e) =>
              mode === "ssh" ? setSshTarget(e.target.value) : setNasPath(e.target.value)
            }
            className="cb-input flex-1 min-w-[200px]"
          />
          <button
            type="button"
            onClick={handleTestClassic}
            disabled={busy !== null}
            className="cb-btn cb-btn-secondary"
          >
            Testar
          </button>
          <button
            type="button"
            onClick={handleSyncClassic}
            disabled={busy !== null}
            className="cb-btn cb-btn-secondary"
          >
            Rsync
          </button>
        </div>

        {testRes && (
          <div
            className={`flex flex-wrap items-center justify-between gap-3 border-l-2 pl-3 py-1 text-sm ${
              testRes.ok ? "border-ok text-ok" : "border-warn text-warn"
            }`}
          >
            <span>{testRes.message}</span>
            {testRes.tailscale_auth_url && (
              <button
                type="button"
                onClick={() => invoke("cmd_open_url", { url: testRes.tailscale_auth_url })}
                className="cb-btn cb-btn-sm cb-btn-secondary"
              >
                Autenticar Tailscale SSH
              </button>
            )}
          </div>
        )}
      </section>
    </div>
  );
}
