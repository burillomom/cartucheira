import { useEffect, useRef, useState } from "react";

interface GamepadCallbacks {
  onConfirm?: () => void;
  onCancel?: () => void;
  onDirection?: (dir: "up" | "down" | "left" | "right") => void;
  enabled: boolean;
}

/**
 * Lightweight HTML5 Gamepad API hook for Steam Console Mode / sofa navigation.
 * Supports DualSense / Xbox standard mappings with clean repeat debounce.
 */
export function useGamepad({ onConfirm, onCancel, onDirection, enabled }: GamepadCallbacks) {
  const [connectedName, setConnectedName] = useState<string | null>(null);
  const lastMoveRef = useRef(0);
  const lastButtonsRef = useRef<Record<number, boolean>>({});

  useEffect(() => {
    const onConnect = (e: GamepadEvent) => setConnectedName(e.gamepad.id);
    const onDisconnect = () => setConnectedName(null);
    window.addEventListener("gamepadconnected", onConnect);
    window.addEventListener("gamepaddisconnected", onDisconnect);

    const existing = navigator.getGamepads?.().find(Boolean);
    if (existing) setConnectedName(existing.id);

    return () => {
      window.removeEventListener("gamepadconnected", onConnect);
      window.removeEventListener("gamepaddisconnected", onDisconnect);
    };
  }, []);

  useEffect(() => {
    if (!enabled) return;
    let raf = 0;
    const poll = () => {
      const pads = navigator.getGamepads?.() || [];
      const pad = pads.find(Boolean);
      if (pad) {
        const now = performance.now();
        const pressed = (idx: number) => !!pad.buttons[idx]?.pressed;
        const justPressed = (idx: number) => {
          const p = pressed(idx);
          const prev = !!lastButtonsRef.current[idx];
          lastButtonsRef.current[idx] = p;
          return p && !prev;
        };

        if (justPressed(0)) onConfirm?.(); // A / Cross
        if (justPressed(1)) onCancel?.();  // B / Circle

        if (now - lastMoveRef.current > 190) {
          const ax = pad.axes[0] || 0;
          const ay = pad.axes[1] || 0;
          if (pressed(12) || ay < -0.55) {
            onDirection?.("up");
            lastMoveRef.current = now;
          } else if (pressed(13) || ay > 0.55) {
            onDirection?.("down");
            lastMoveRef.current = now;
          } else if (pressed(14) || ax < -0.55) {
            onDirection?.("left");
            lastMoveRef.current = now;
          } else if (pressed(15) || ax > 0.55) {
            onDirection?.("right");
            lastMoveRef.current = now;
          }
        }
      }
      raf = requestAnimationFrame(poll);
    };
    raf = requestAnimationFrame(poll);
    return () => cancelAnimationFrame(raf);
  }, [enabled, onConfirm, onCancel, onDirection]);

  return { connectedName };
}
