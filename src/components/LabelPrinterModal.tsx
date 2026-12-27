import { useMemo, useState } from "react";
import { Printer, X } from "lucide-react";
import type { Drive } from "../types";
import { formatBytes } from "../utils/format";
import { CartucheiraMark } from "./CartucheiraBrand";

interface Props {
  drives: Drive[];
  onClose: () => void;
}

type PresetId =
  | "sata_25"
  | "nvme_case"
  | "nvme_compact"
  | "sata_spine"
  | "usb_mini"
  | "custom";

interface LabelPreset {
  id: PresetId;
  label: string;
  w: number;
  h: number;
}

interface DriveLabelConfig {
  included: boolean;
  preset: PresetId;
  w: number;
  h: number;
}

const LABEL_PRESETS: LabelPreset[] = [
  { id: "sata_25", label: 'Case 2.5" SATA (88 x 56 mm)', w: 88, h: 56 },
  { id: "nvme_case", label: "Case NVMe M.2 (78 x 26 mm)", w: 78, h: 26 },
  { id: "nvme_compact", label: "NVMe compacto (60 x 18 mm)", w: 60, h: 18 },
  { id: "sata_spine", label: 'Lombada 2.5" (80 x 11 mm)', w: 80, h: 11 },
  { id: "usb_mini", label: "Pendrive / SD (36 x 14 mm)", w: 36, h: 14 },
  { id: "custom", label: "Personalizado (mm)", w: 80, h: 40 },
];

function defaultPresetForDrive(drive: Drive): LabelPreset {
  if (drive.drive_type === "nvme") {
    return LABEL_PRESETS.find((p) => p.id === "nvme_case")!;
  }
  if (drive.drive_type === "usb") {
    return LABEL_PRESETS.find((p) => p.id === "usb_mini")!;
  }
  return LABEL_PRESETS.find((p) => p.id === "sata_25")!;
}

function clampMm(val: number, min: number, max: number): number {
  if (!Number.isFinite(val)) return min;
  return Math.max(min, Math.min(max, Math.round(val)));
}

export function LabelPrinterModal({ drives, onClose }: Props) {
  const external = useMemo(() => drives.filter((d) => !d.is_internal), [drives]);
  const [showCropMarks, setShowCropMarks] = useState(true);

  const [configs, setConfigs] = useState<Record<string, DriveLabelConfig>>(() => {
    const init: Record<string, DriveLabelConfig> = {};
    for (const d of external) {
      const p = defaultPresetForDrive(d);
      init[d.id] = { included: true, preset: p.id, w: p.w, h: p.h };
    }
    return init;
  });

  const getConfig = (d: Drive): DriveLabelConfig => {
    const existing = configs[d.id];
    if (existing) return existing;
    const p = defaultPresetForDrive(d);
    return { included: true, preset: p.id, w: p.w, h: p.h };
  };

  const updateConfig = (id: string, patch: Partial<DriveLabelConfig>) => {
    setConfigs((prev) => {
      const drive = external.find((d) => d.id === id);
      const base =
        prev[id] ||
        (drive
          ? (() => {
              const p = defaultPresetForDrive(drive);
              return { included: true, preset: p.id, w: p.w, h: p.h };
            })()
          : { included: true, preset: "sata_25" as PresetId, w: 88, h: 56 });
      return { ...prev, [id]: { ...base, ...patch } };
    });
  };

  const handlePresetChange = (driveId: string, presetId: PresetId) => {
    const found = LABEL_PRESETS.find((p) => p.id === presetId);
    if (!found || presetId === "custom") {
      updateConfig(driveId, { preset: "custom" });
      return;
    }
    updateConfig(driveId, { preset: presetId, w: found.w, h: found.h });
  };

  const includedDrives = external.filter((d) => getConfig(d).included);

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-overlay p-4"
      onClick={onClose}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="cb-modal-enter w-full max-w-5xl max-h-[90vh] bg-paper-2 shadow-[var(--shadow-card)] flex flex-col overflow-hidden"
      >
        <div className="cb-no-print flex flex-wrap items-start justify-between gap-4 px-6 py-4 border-b border-rule">
          <div>
            <h2 className="cb-head text-2xl text-ink">Etiquetas físicas (A4)</h2>
            <p className="text-xs text-muted mt-1">
              Tamanho ajustado automaticamente por tipo de SSD. Na impressão, escolha A4 em escala 100%.
            </p>
          </div>
          <div className="flex items-center gap-2">
            <button
              type="button"
              onClick={() => window.print()}
              disabled={includedDrives.length === 0}
              className="cb-btn cb-btn-sm cb-btn-primary"
            >
              <Printer className="w-3.5 h-3.5" /> Imprimir A4
            </button>
            <button
              type="button"
              aria-label="Fechar"
              onClick={onClose}
              className="cb-btn cb-btn-sm cb-btn-ghost"
            >
              <X className="w-4 h-4" />
            </button>
          </div>
        </div>

        <div className="flex-1 overflow-y-auto flex flex-col lg:flex-row min-h-0">
          {/* Config panel */}
          <div className="cb-no-print lg:w-96 shrink-0 p-5 border-b lg:border-b-0 lg:border-r border-rule space-y-4 overflow-y-auto">
            <div className="flex items-center justify-between gap-2">
              <span className="cb-label">Drives e formatos (mm)</span>
              <label className="flex items-center gap-2 text-xs text-ink-2 cursor-pointer">
                <input
                  type="checkbox"
                  checked={showCropMarks}
                  onChange={(e) => setShowCropMarks(e.target.checked)}
                  className="accent-[var(--color-accent)]"
                />
                Marcas de corte (2 mm)
              </label>
            </div>

            {external.length === 0 ? (
              <p className="text-xs text-muted py-4">Nenhum drive externo cadastrado.</p>
            ) : (
              <div className="divide-y divide-rule border-t border-b border-rule">
                {external.map((d) => {
                  const cfg = getConfig(d);
                  return (
                    <div key={d.id} className="py-3 space-y-2">
                      <label className="flex items-center justify-between gap-2 cursor-pointer">
                        <span className="flex items-center gap-2 min-w-0">
                          <input
                            type="checkbox"
                            checked={cfg.included}
                            onChange={(e) => updateConfig(d.id, { included: e.target.checked })}
                            className="accent-[var(--color-accent)]"
                          />
                          <span className="text-sm font-medium text-ink truncate">
                            {d.nickname}
                          </span>
                        </span>
                        <span className="text-xs text-muted cb-num shrink-0">
                          {d.bay_code} · {d.drive_type.toUpperCase()}
                        </span>
                      </label>

                      <select
                        aria-label={`Formato de etiqueta para ${d.nickname}`}
                        value={cfg.preset}
                        disabled={!cfg.included}
                        onChange={(e) => handlePresetChange(d.id, e.target.value as PresetId)}
                        className="cb-input w-full h-8 text-xs"
                      >
                        {LABEL_PRESETS.map((p) => (
                          <option key={p.id} value={p.id}>
                            {p.label}
                          </option>
                        ))}
                      </select>

                      <div className="grid grid-cols-2 gap-2">
                        <label className="space-y-1">
                          <span className="text-[11px] text-muted block">Largura (mm)</span>
                          <input
                            type="number"
                            min={25}
                            max={185}
                            value={cfg.w}
                            disabled={!cfg.included}
                            onChange={(e) =>
                              updateConfig(d.id, {
                                preset: "custom",
                                w: clampMm(Number(e.target.value), 25, 185),
                              })
                            }
                            className="cb-input w-full h-8 text-xs cb-num"
                          />
                        </label>
                        <label className="space-y-1">
                          <span className="text-[11px] text-muted block">Altura (mm)</span>
                          <input
                            type="number"
                            min={10}
                            max={120}
                            value={cfg.h}
                            disabled={!cfg.included}
                            onChange={(e) =>
                              updateConfig(d.id, {
                                preset: "custom",
                                h: clampMm(Number(e.target.value), 10, 120),
                              })
                            }
                            className="cb-input w-full h-8 text-xs cb-num"
                          />
                        </label>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {/* Scaled A4 preview */}
          <div className="flex-1 overflow-auto bg-paper p-6 flex justify-center items-start">
            <div
              className="origin-top"
              style={{
                width: "210mm",
                transform: "scale(0.68)",
                marginBottom: "-90mm",
              }}
            >
              <div
                id="printable-label-sheet"
                className="cb-print-sheet shadow-[var(--shadow-card)]"
              >
                <div className="flex items-center justify-between border-b border-current/25 pb-2 mb-6 text-[10px] cb-num">
                  <span className="inline-flex items-center gap-1.5 font-medium">
                    <CartucheiraMark size={13} mono />
                    <span>Cartucheira · Folha A4 (210 x 297 mm)</span>
                  </span>
                  <span>
                    {includedDrives.length}{" "}
                    {includedDrives.length === 1 ? "etiqueta" : "etiquetas"}
                  </span>
                </div>

                {includedDrives.length === 0 ? (
                  <p className="text-xs opacity-60 py-10">
                    Selecione pelo menos um drive para montar a folha A4.
                  </p>
                ) : (
                  <div className="flex flex-wrap items-start content-start gap-[6mm]">
                    {includedDrives.map((d) => {
                      const cfg = getConfig(d);
                      const cap =
                        d.total_bytes > 0
                          ? formatBytes(d.total_bytes)
                          : `${d.game_count} jogos`;
                      const meta = `${d.drive_type.toUpperCase()}${
                        d.filesystem ? ` ${d.filesystem.toUpperCase()}` : ""
                      }`;
                      const shortId = d.id.slice(0, 12);

                      return (
                        <div
                          key={d.id}
                          style={{ width: `${cfg.w}mm`, height: `${cfg.h}mm` }}
                          className={`cb-print-card ${
                            showCropMarks ? "cb-print-card--crop" : ""
                          }`}
                        >
                          {cfg.h >= 40 ? (
                            <div className="w-full h-full p-[3.5mm] flex flex-col justify-between">
                              <div className="flex items-baseline justify-between gap-2 text-[10px] cb-num">
                                <span className="font-semibold">{d.bay_code}</span>
                                <span>{meta}</span>
                              </div>
                              <div className="min-w-0">
                                <p className="cb-head text-lg leading-tight truncate">
                                  {d.nickname}
                                </p>
                                <p className="text-[9px] opacity-70 truncate mt-1 cb-num">
                                  ID: {d.id}
                                </p>
                              </div>
                              <div className="flex items-center justify-between text-[9px] border-t border-current/25 pt-1.5 cb-num">
                                <span className="inline-flex items-center gap-1">
                                  <CartucheiraMark size={10} mono />
                                  <span>Cartucheira</span>
                                </span>
                                <span>{cap}</span>
                              </div>
                            </div>
                          ) : cfg.h >= 20 ? (
                            <div className="w-full h-full px-[3mm] py-[2mm] flex flex-col justify-between">
                              <div className="flex items-baseline justify-between gap-2 min-w-0">
                                <span className="text-[11px] font-semibold truncate">
                                  {d.nickname}
                                </span>
                                <span className="text-[9px] font-medium cb-num shrink-0">
                                  {d.bay_code}
                                </span>
                              </div>
                              <div className="flex items-baseline justify-between gap-2 text-[8.5px] border-t border-current/25 pt-1 cb-num">
                                <span className="truncate">
                                  {meta} · {shortId}
                                </span>
                                <span className="shrink-0 font-medium">{cap}</span>
                              </div>
                            </div>
                          ) : (
                            <div className="w-full h-full px-[2.5mm] flex items-center justify-between gap-2 leading-none">
                              <span className="text-[8.5px] font-semibold cb-num shrink-0">
                                {d.bay_code}
                              </span>
                              <span className="text-[9px] font-medium truncate">
                                {d.nickname}
                              </span>
                              <span className="text-[8px] cb-num shrink-0">{cap}</span>
                            </div>
                          )}
                        </div>
                      );
                    })}
                  </div>
                )}

                {/* Physical 50 mm calibration ruler */}
                <div className="mt-auto pt-6 border-t border-current/20 flex flex-col gap-1.5">
                  <div className="relative flex items-center" style={{ width: "50mm", height: "3mm" }}>
                    <div className="w-full border-t-[1.5px] border-current" />
                    <div className="absolute left-0 inset-y-0 border-l-[1.5px] border-current" />
                    <div className="absolute right-0 inset-y-0 border-r-[1.5px] border-current" />
                    <div className="absolute left-1/2 top-0.5 bottom-0.5 border-l border-current" />
                  </div>
                  <span className="text-[8.5px] opacity-75 cb-num">
                    Régua de conferência: 50 mm (esc. 100%)
                  </span>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
