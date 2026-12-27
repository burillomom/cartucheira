import {
  PlugZap,
  Power,
  Settings2,
} from "lucide-react";
import type { Drive, HomelabServerHealth } from "../types";
import { formatBytes, formatUsbSpeed } from "../utils/format";

interface Props {
  drives: Drive[];
  selectedDriveId: string | null;
  onSelectDrive: (id: string | null) => void;
  onEditDrive: (drive: Drive) => void;
  onMountDrive: (drive: Drive) => void;
  onEjectDrive: (drive: Drive) => void;
  homelabHealth?: HomelabServerHealth | null;
  onOpenHomelab?: () => void;
}

export function HardwareDock({
  drives,
  selectedDriveId,
  onSelectDrive,
  onEditDrive,
  onMountDrive,
  onEjectDrive,
  homelabHealth,
  onOpenHomelab,
}: Props) {
  const onlineCount = drives.filter((d) => d.is_online).length;

  return (
    <section aria-label="Drives cadastrados" className="bg-paper-2 border-b border-rule">
      <div className="cb-container flex items-center justify-between gap-4 py-2.5">
        <div className="flex items-baseline gap-3 min-w-0">
          <span className="text-sm font-medium text-ink">Drives</span>
          <span className="text-xs text-muted cb-num">
            {onlineCount} de {drives.length} conectados
          </span>
        </div>
        {selectedDriveId && (
          <button
            type="button"
            onClick={() => onSelectDrive(null)}
            className="cb-btn cb-btn-sm cb-btn-ghost"
          >
            Mostrar todos
          </button>
        )}
      </div>

      <div className="cb-container px-0">
        <div className="cb-dock-strip">
          {drives.map((d) => {
            const isSelected = selectedDriveId === d.id;
            const ratio = d.total_bytes > 0 ? Math.min(1, d.used_bytes / d.total_bytes) : 0;
            const usbLabel = formatUsbSpeed(d.usb_speed_mbps);
            const isSlowUsb =
              !d.is_internal && d.usb_speed_mbps !== null && (d.usb_speed_mbps ?? 9999) <= 480;
            const stateText =
              d.is_online && d.is_mounted
                ? "Conectado"
                : d.is_online
                ? "Não montado"
                : "Offline";
            const stateClass =
              d.is_online && d.is_mounted
                ? "text-ok"
                : d.is_online
                ? "text-warn"
                : "text-muted";

            return (
              <div
                key={d.id}
                role="button"
                tabIndex={0}
                onClick={() => onSelectDrive(isSelected ? null : d.id)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    onSelectDrive(isSelected ? null : d.id);
                  }
                }}
                className={`cb-bay ${
                  d.is_online && d.is_mounted ? "cb-bay--online" : ""
                } ${isSelected ? "cb-bay--active" : ""} ${
                  !d.is_online ? "cb-bay--offline" : ""
                }`}
              >
                <div className="flex items-start justify-between gap-2">
                  <div className="min-w-0">
                    <div className="text-sm font-medium text-ink truncate">{d.nickname}</div>
                    <div className="flex items-center gap-2 text-xs text-muted mt-0.5">
                      <span className="cb-num">{d.bay_code}</span>
                      <span>{d.drive_type === "internal" ? "Interno" : d.drive_type.toUpperCase()}</span>
                      <span className={stateClass}>{stateText}</span>
                    </div>
                  </div>

                  <div
                    className="flex items-center gap-0.5 shrink-0"
                    onClick={(e) => e.stopPropagation()}
                  >
                    {d.is_online && !d.is_internal && d.is_mounted && (
                      <button
                        type="button"
                        title="Ejetar com segurança"
                        aria-label={`Ejetar ${d.nickname}`}
                        onClick={() => onEjectDrive(d)}
                        className="cb-btn cb-btn-sm cb-btn-ghost"
                      >
                        <Power className="w-3.5 h-3.5" />
                      </button>
                    )}
                    {d.is_online && !d.is_internal && !d.is_mounted && (
                      <button
                        type="button"
                        title="Montar drive"
                        aria-label={`Montar ${d.nickname}`}
                        onClick={() => onMountDrive(d)}
                        className="cb-btn cb-btn-sm cb-btn-ghost text-accent"
                      >
                        <PlugZap className="w-3.5 h-3.5" />
                      </button>
                    )}
                    <button
                      type="button"
                      title="Configurar drive"
                      aria-label={`Configurar ${d.nickname}`}
                      onClick={() => onEditDrive(d)}
                      className="cb-btn cb-btn-sm cb-btn-ghost"
                    >
                      <Settings2 className="w-3.5 h-3.5" />
                    </button>
                  </div>
                </div>

                <div className="mt-3">
                  <div className="cb-meter">
                    <div
                      className={`cb-meter-fill ${ratio > 0.88 ? "cb-meter-fill--warn" : ""}`}
                      style={{ transform: `scaleX(${d.total_bytes > 0 ? ratio : 0})` }}
                    />
                  </div>
                  <div className="flex items-center justify-between gap-2 text-xs text-muted mt-1.5 cb-num">
                    <span className="truncate">
                      {d.total_bytes > 0
                        ? `${formatBytes(d.used_bytes)} de ${formatBytes(d.total_bytes)}`
                        : "Na gaveta"}
                    </span>
                    <span className="shrink-0">
                      {d.game_count} {d.game_count === 1 ? "jogo" : "jogos"}
                    </span>
                  </div>
                </div>

                {(d.temperature_c !== null && d.temperature_c !== undefined) ||
                usbLabel ||
                d.bench_read_mbps ? (
                  <div className="flex items-center gap-3 mt-1.5 text-xs text-muted cb-num">
                    {d.temperature_c !== null && d.temperature_c !== undefined && (
                      <span>{d.temperature_c.toFixed(0)} °C</span>
                    )}
                    {usbLabel && (
                      <span className={isSlowUsb ? "text-warn" : ""}>{usbLabel}</span>
                    )}
                    {d.bench_read_mbps && <span>{d.bench_read_mbps.toFixed(0)} MB/s</span>}
                  </div>
                ) : null}
              </div>
            );
          })}

          {homelabHealth && (
            <div
              role="button"
              tabIndex={0}
              onClick={() => onOpenHomelab?.()}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onOpenHomelab?.();
                }
              }}
              className={`cb-bay ${
                homelabHealth.online ? "cb-bay--online" : "cb-bay--offline"
              }`}
            >
              <div className="flex items-start justify-between gap-2">
                <div className="min-w-0">
                  <div className="text-sm font-medium text-ink truncate">Homelab NAS</div>
                  <div className="flex items-center gap-2 text-xs text-muted mt-0.5">
                    <span className="cb-num">NAS-01</span>
                    <span className={homelabHealth.online ? "text-accent" : "text-muted"}>
                      {homelabHealth.online ? "Online" : "Offline"}
                    </span>
                  </div>
                </div>
              </div>

              <div className="mt-3">
                <div className="cb-meter">
                  <div
                    className="cb-meter-fill"
                    style={{
                      transform: `scaleX(${
                        homelabHealth.online && homelabHealth.disk_total_bytes > 0
                          ? Math.min(1, homelabHealth.disk_used_bytes / homelabHealth.disk_total_bytes)
                          : 0
                      })`,
                    }}
                  />
                </div>
                <div className="flex items-center justify-between gap-2 text-xs text-muted mt-1.5 cb-num">
                  <span>
                    {homelabHealth.online && homelabHealth.disk_total_bytes > 0
                      ? `${formatBytes(homelabHealth.disk_free_bytes)} livres`
                      : "Servidor indisponível"}
                  </span>
                  <span>{homelabHealth.archives_count} arq.</span>
                </div>
              </div>

              <div className="flex items-center gap-3 mt-1.5 text-xs text-muted cb-num">
                <span>{homelabHealth.snapshots_count} snapshots</span>
                {homelabHealth.pending_queue_count > 0 && (
                  <span className="text-accent">{homelabHealth.pending_queue_count} na fila</span>
                )}
              </div>
            </div>
          )}
        </div>
      </div>
    </section>
  );
}
