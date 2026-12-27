import { X } from "lucide-react";
import type { Drive, Game } from "../types";

interface Props {
  game: Game;
  drive?: Drive;
  onCancel: () => void;
}

export function CartridgeWaitModal({ game, drive, onCancel }: Props) {
  return (
    <div className="fixed inset-0 z-40 flex items-center justify-center bg-overlay p-6">
      <div className="cb-modal-enter relative w-full max-w-lg bg-paper-2 p-8 shadow-[var(--shadow-card)] space-y-6">
        <button
          type="button"
          aria-label="Cancelar"
          onClick={onCancel}
          className="cb-btn cb-btn-sm cb-btn-ghost absolute top-4 right-4"
        >
          <X className="w-4 h-4" />
        </button>

        <div className="space-y-2 pr-8">
          <h2 className="cb-head text-3xl text-ink">
            Conecte {drive?.nickname || game.drive_nickname}
          </h2>
          <p className="text-sm text-muted leading-relaxed">
            Assim que o drive ({drive?.bay_code || "EXT"}) for reconhecido pelo UDisks2, o jogo{" "}
            <strong className="text-ink font-medium">{game.title}</strong> será iniciado.
          </p>
        </div>

        <div className="cb-meter" role="status" aria-label="Aguardando conexão do SSD">
          <div className="cb-meter-wait" />
        </div>

        <div className="flex items-center justify-between pt-2 border-t border-rule">
          <span className="text-xs text-muted">Aguardando USB…</span>
          <button type="button" onClick={onCancel} className="cb-btn cb-btn-sm cb-btn-secondary">
            Cancelar
          </button>
        </div>
      </div>
    </div>
  );
}
