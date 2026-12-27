import { useState } from "react";
import { X } from "lucide-react";
import type { Drive } from "../types";

interface Props {
  drive: Drive | null;
  onClose: () => void;
  onSave: (patch: {
    id: string;
    nickname: string;
    color: string;
    bay_code: string;
    drive_type_override: string | null;
    auto_mount: boolean;
    is_hidden: boolean;
    custom_scan_paths: string[];
  }) => void;
  onBenchmark: (drive: Drive) => Promise<number | null>;
}

const STICKER_OPTIONS = [
  { label: "Azure", value: "oklch(80% 0.11 230)" },
  { label: "Prata", value: "oklch(84% 0.02 256)" },
  { label: "Cobalto", value: "oklch(62% 0.14 258)" },
  { label: "Sálvia", value: "oklch(74% 0.1 165)" },
  { label: "Âmbar", value: "oklch(80% 0.11 82)" },
  { label: "Grafite", value: "oklch(48% 0.04 264)" },
];

export function DriveSettingsModal({ drive, onClose, onSave, onBenchmark }: Props) {
  const [nickname, setNickname] = useState(drive?.nickname || "");
  const [bayCode, setBayCode] = useState(drive?.bay_code || "BAY-01");
  const [color, setColor] = useState(drive?.color || STICKER_OPTIONS[0].value);
  const [typeOverride, setTypeOverride] = useState(drive?.drive_type_override || "");
  const [autoMount, setAutoMount] = useState(drive?.auto_mount ?? true);
  const [isHidden, setIsHidden] = useState(drive?.is_hidden ?? false);
  const [customPaths, setCustomPaths] = useState((drive?.custom_scan_paths || []).join("\n"));
  const [benching, setBenching] = useState(false);
  const [benchRes, setBenchRes] = useState<number | null>(drive?.bench_read_mbps ?? null);

  if (!drive) return null;

  const handleBench = async () => {
    setBenching(true);
    const res = await onBenchmark(drive);
    if (res !== null) setBenchRes(res);
    setBenching(false);
  };

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-overlay p-4"
      onClick={onClose}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="cb-modal-enter w-full max-w-md bg-paper-2 shadow-[var(--shadow-card)]"
      >
        <div className="flex items-center justify-between px-6 py-4 border-b border-rule">
          <h2 className="cb-head text-xl text-ink">Configurar drive</h2>
          <button
            type="button"
            aria-label="Fechar"
            onClick={onClose}
            className="cb-btn cb-btn-sm cb-btn-ghost"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="p-6 space-y-4">
          <div className="grid grid-cols-3 gap-3">
            <div className="col-span-2 space-y-1.5">
              <label htmlFor="drv-nick" className="cb-label block">
                Apelido
              </label>
              <input
                id="drv-nick"
                value={nickname}
                onChange={(e) => setNickname(e.target.value)}
                className="cb-input w-full"
              />
            </div>
            <div className="space-y-1.5">
              <label htmlFor="drv-bay" className="cb-label block">
                Código
              </label>
              <input
                id="drv-bay"
                value={bayCode}
                onChange={(e) => setBayCode(e.target.value)}
                className="cb-input w-full cb-num"
              />
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div className="space-y-1.5">
              <label htmlFor="drv-type" className="cb-label block">
                Tipo de SSD
              </label>
              <select
                id="drv-type"
                value={typeOverride}
                onChange={(e) => setTypeOverride(e.target.value)}
                className="cb-input w-full"
              >
                <option value="">Automático ({drive.drive_type.toUpperCase()})</option>
                <option value="nvme">NVMe</option>
                <option value="sata">SATA</option>
                <option value="usb">USB ou SD</option>
              </select>
            </div>
            <div className="space-y-1.5">
              <label htmlFor="drv-color" className="cb-label block">
                Cor da etiqueta
              </label>
              <select
                id="drv-color"
                value={color}
                onChange={(e) => setColor(e.target.value)}
                className="cb-input w-full"
              >
                {STICKER_OPTIONS.map((opt) => (
                  <option key={opt.value} value={opt.value}>
                    {opt.label}
                  </option>
                ))}
              </select>
            </div>
          </div>

          <label className="flex items-center gap-2.5 text-sm text-ink-2 cursor-pointer">
            <input
              type="checkbox"
              checked={autoMount}
              onChange={(e) => setAutoMount(e.target.checked)}
              className="accent-[var(--color-accent)]"
            />
            Montar automaticamente ao conectar (UDisks2)
          </label>
          <label className="flex items-center gap-2.5 text-sm text-ink-2 cursor-pointer">
            <input
              type="checkbox"
              checked={isHidden}
              onChange={(e) => setIsHidden(e.target.checked)}
              className="accent-[var(--color-accent)]"
            />
            Ocultar este drive do Dock
          </label>

          <div className="space-y-1.5">
            <label htmlFor="drv-paths" className="cb-label block">
              Pastas extras de varredura (uma por linha)
            </label>
            <textarea
              id="drv-paths"
              rows={2}
              value={customPaths}
              onChange={(e) => setCustomPaths(e.target.value)}
              placeholder="/run/media/usuario/drive/Jogos"
              className="cb-textarea w-full"
            />
          </div>

          {drive.is_online && drive.is_mounted && (
            <div className="flex items-center justify-between gap-4 py-3 border-t border-b border-rule">
              <div>
                <p className="text-sm text-ink font-medium">Benchmark de leitura</p>
                <p className="text-xs text-muted cb-num">
                  {benchRes ? `${benchRes.toFixed(0)} MB/s medidos` : "Não medido"}
                </p>
              </div>
              <button
                type="button"
                onClick={handleBench}
                disabled={benching}
                className="cb-btn cb-btn-sm cb-btn-secondary"
              >
                {benching ? "Medindo…" : "Testar 3 s"}
              </button>
            </div>
          )}

          <p className="text-xs text-muted cb-num break-all">
            ID: {drive.id}
            {drive.serial ? `, serial ${drive.serial}` : ""}
          </p>
        </div>

        <div className="flex justify-end gap-2 px-6 py-4 border-t border-rule">
          <button type="button" onClick={onClose} className="cb-btn cb-btn-secondary">
            Cancelar
          </button>
          <button
            type="button"
            onClick={() => {
              onSave({
                id: drive.id,
                nickname: nickname.trim() || drive.nickname,
                color,
                bay_code: bayCode.trim() || drive.bay_code,
                drive_type_override: typeOverride || null,
                auto_mount: autoMount,
                is_hidden: isHidden,
                custom_scan_paths: customPaths
                  .split("\n")
                  .map((s) => s.trim())
                  .filter(Boolean),
              });
              onClose();
            }}
            className="cb-btn cb-btn-primary"
          >
            Salvar
          </button>
        </div>
      </div>
    </div>
  );
}
