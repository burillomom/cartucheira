interface MarkProps {
  size?: number;
  mono?: boolean;
  className?: string;
}

export function CartucheiraMark({ size = 26, mono = false, className = "" }: MarkProps) {
  const accentFill = mono ? "currentColor" : "var(--color-accent)";
  const secondaryFill = mono ? "currentColor" : "var(--color-accent-2)";
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden="true"
      className={className}
    >
      {/* Chamfered cartridge casing */}
      <path
        d="M4 3H22L28 9V29H4V18H7V13H4V3Z"
        stroke="currentColor"
        strokeWidth="1.75"
        strokeLinejoin="miter"
      />
      {/* Corner chamfer tab */}
      <path d="M22 3L28 9H22V3Z" fill={secondaryFill} />
      {/* Grip / circuit bars */}
      <path
        d="M9 11H18M10 14.5H23M9 18H19"
        stroke="currentColor"
        strokeWidth="1.5"
        strokeLinecap="square"
      />
      {/* SSD edge contact pins */}
      <rect x="8" y="22.5" width="2.5" height="4" fill={accentFill} />
      <rect x="12.5" y="22.5" width="2.5" height="4" fill={accentFill} />
      <rect x="17" y="22.5" width="2.5" height="4" fill={accentFill} />
      <rect x="21.5" y="22.5" width="2.5" height="4" fill={accentFill} />
    </svg>
  );
}

export function CartucheiraWordmark() {
  return (
    <span className="inline-flex items-center gap-2.5 text-ink">
      <CartucheiraMark size={26} />
      <span className="inline-flex items-baseline gap-1.5">
        <span className="cb-wordmark text-xl text-ink">Cartucheira</span>
        <span className="font-mono text-[11px] text-accent-2">v0.1</span>
      </span>
    </span>
  );
}
