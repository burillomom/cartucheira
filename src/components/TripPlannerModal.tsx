import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { X } from "lucide-react";
import type { Game, TripPlanResult } from "../types";
import { formatBytes } from "../utils/format";

interface Props {
  games: Game[];
  onClose: () => void;
}

export function TripPlannerModal({ games, onClose }: Props) {
  const [selected, setSelected] = useState<string[]>([]);
  const [plan, setPlan] = useState<TripPlanResult | null>(null);

  useEffect(() => {
    if (selected.length === 0) {
      setPlan(null);
      return;
    }
    invoke<TripPlanResult>("cmd_compute_trip_plan", { gameIds: selected }).then(setPlan);
  }, [selected]);

  const toggle = (id: string) => {
    setSelected((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-overlay p-4"
      onClick={onClose}
    >
      <div
        onClick={(e) => e.stopPropagation()}
        className="cb-modal-enter w-full max-w-3xl max-h-[85vh] bg-paper-2 shadow-[var(--shadow-card)] flex flex-col overflow-hidden"
      >
        <div className="flex items-start justify-between px-6 py-4 border-b border-rule">
          <div>
            <h2 className="cb-head text-2xl text-ink">Modo mochila</h2>
            <p className="text-xs text-muted mt-1">
              Escolha os jogos e veja o menor conjunto de SSDs físicos necessário.
            </p>
          </div>
          <button
            type="button"
            aria-label="Fechar"
            onClick={onClose}
            className="cb-btn cb-btn-sm cb-btn-ghost"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 flex-1 min-h-0 overflow-hidden">
          <div className="p-4 border-r border-rule overflow-y-auto divide-y divide-rule">
            {games.map((g) => {
              const checked = selected.includes(g.id);
              return (
                <label
                  key={g.id}
                  className={`flex items-center justify-between gap-2 px-2 py-2.5 text-sm cursor-pointer transition-colors duration-150 ${
                    checked ? "bg-paper-3 text-ink" : "text-ink-2 hover:bg-paper-3"
                  }`}
                >
                  <div className="flex items-center gap-2.5 min-w-0">
                    <input
                      type="checkbox"
                      checked={checked}
                      onChange={() => toggle(g.id)}
                      className="accent-[var(--color-accent)]"
                    />
                    <span className="truncate">{g.title}</span>
                  </div>
                  <span className="text-xs text-muted cb-num shrink-0">
                    {g.drive_bay_code || "INT"}
                  </span>
                </label>
              );
            })}
          </div>

          <div className="p-6 overflow-y-auto space-y-6 bg-paper">
            {!plan ? (
              <p className="text-sm text-muted py-12">
                Marque os jogos desejados à esquerda para calcular os drives.
              </p>
            ) : (
              <>
                <div className="grid grid-cols-2 border-t border-b border-rule">
                  <div className="py-4 pr-4">
                    <div className="cb-fig text-3xl text-accent">{plan.required_drives.length}</div>
                    <div className="text-xs text-muted mt-1.5">SSDs externos</div>
                  </div>
                  <div className="py-4 pl-4 border-l border-rule">
                    <div className="cb-fig text-3xl text-ink">{formatBytes(plan.total_bytes)}</div>
                    <div className="text-xs text-muted mt-1.5">Volume total</div>
                  </div>
                </div>

                <div className="space-y-2">
                  <h3 className="text-xs font-medium text-muted">Levar na mochila</h3>
                  {plan.required_drives.length === 0 ? (
                    <p className="text-sm text-ok">
                      Nenhum SSD externo necessário. Tudo está no interno.
                    </p>
                  ) : (
                    <div className="divide-y divide-rule border-t border-b border-rule">
                      {plan.required_drives.map((d) => (
                        <div key={d.id} className="py-3 flex items-baseline justify-between gap-2">
                          <span className="text-sm font-medium text-ink">{d.nickname}</span>
                          <span className="text-xs text-muted cb-num">
                            {d.bay_code} {d.drive_type.toUpperCase()}
                          </span>
                        </div>
                      ))}
                    </div>
                  )}
                </div>

                {plan.suggestions.length > 0 && (
                  <div className="space-y-2">
                    <h3 className="text-xs font-medium text-muted">Sugestões</h3>
                    <div className="space-y-2">
                      {plan.suggestions.map((s, idx) => (
                        <p key={idx} className="text-xs text-ink-2 border-l-2 border-accent pl-3 py-1">
                          {s.replace(/^[^\wÀ-ú]+/, "")}
                        </p>
                      ))}
                    </div>
                  </div>
                )}
              </>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}
