import { useId } from "react";

export function Logo({ size = 34, className = "" }: { size?: number; className?: string }) {
  const id = useId().replace(/:/g, "");
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 48 48"
      fill="none"
      className={className}
      aria-hidden
    >
      <defs>
        <linearGradient id={`lg-${id}`} x1="6" y1="4" x2="44" y2="46" gradientUnits="userSpaceOnUse">
          <stop stopColor="rgb(var(--accent))" stopOpacity="1" />
          <stop offset="1" stopColor="#22d3ee" stopOpacity="0.9" />
        </linearGradient>
        <linearGradient id={`sh-${id}`} x1="24" y1="12" x2="24" y2="38" gradientUnits="userSpaceOnUse">
          <stop stopColor="white" stopOpacity="0.98" />
          <stop offset="1" stopColor="white" stopOpacity="0.82" />
        </linearGradient>
        <radialGradient id={`gl-${id}`} cx="0.2" cy="0.1" r="0.9">
          <stop stopColor="white" stopOpacity="0.32" />
          <stop offset="1" stopColor="white" stopOpacity="0" />
        </radialGradient>
      </defs>
      <rect x="2" y="2" width="44" height="44" rx="13" fill={`url(#lg-${id})`} />
      <rect x="2" y="2" width="44" height="44" rx="13" fill={`url(#gl-${id})`} />
      <rect x="2.75" y="2.75" width="42.5" height="42.5" rx="12.25" stroke="white" strokeOpacity="0.22" strokeWidth="1.5" />
      <path
        d="M24 11.5v16.2m0 0 6.2-6.2M24 27.7l-6.2-6.2"
        stroke={`url(#sh-${id})`}
        strokeWidth="3.4"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path d="M14.5 33.5h19" stroke="white" strokeOpacity="0.9" strokeWidth="3.4" strokeLinecap="round" />
    </svg>
  );
}

export function BrandWordmark({ compact = false }: { compact?: boolean }) {
  if (compact) {
    return (
      <div className="flex items-center gap-2.5">
        <Logo size={28} />
        <div className="leading-none">
          <div className="font-display text-[13px] font-semibold tracking-[0.14em] text-[var(--text)]">FDMX</div>
          <div className="mt-0.5 text-[9px] font-medium tracking-[0.24em] text-subtle">BY FAHIM</div>
        </div>
      </div>
    );
  }
  return (
    <div className="flex items-center gap-3">
      <Logo size={38} />
      <div className="leading-tight">
        <div className="font-display text-[15px] font-semibold tracking-[0.02em] text-[var(--text)]">
          FAHIM DOWNLOAD
        </div>
        <div className="text-[10px] font-semibold uppercase tracking-[0.3em] accent-text">Manager</div>
      </div>
    </div>
  );
}
