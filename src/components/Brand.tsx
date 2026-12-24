import { useId } from "react";

export function Logo({ size = 36, className = "" }: { size?: number; className?: string }) {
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
        <linearGradient id={`tile-${id}`} x1="4" y1="2" x2="44" y2="46" gradientUnits="userSpaceOnUse">
          <stop stopColor="var(--surface-elevated)" />
          <stop offset="1" stopColor="var(--surface-deep)" />
        </linearGradient>
        <linearGradient id={`mint-${id}`} x1="11" y1="9" x2="37" y2="39" gradientUnits="userSpaceOnUse">
          <stop stopColor="var(--primary-hover)" />
          <stop offset="1" stopColor="var(--primary)" />
        </linearGradient>
      </defs>
      <rect x="2" y="2" width="44" height="44" rx="14" fill={`url(#tile-${id})`} stroke="var(--border)" strokeWidth="1.5" />
      <rect x="3.25" y="3.25" width="41.5" height="41.5" rx="12.75" stroke="var(--logo-ring)" strokeWidth="1" />
      <circle cx="24" cy="24" r="14" fill={`url(#mint-${id})`} />
      <circle cx="24" cy="24" r="14" stroke="rgba(255,255,255,0.38)" strokeWidth="1" />
      <path
        d="M17 14.5h13M17 14.5v19M17 23.5h9"
        stroke="var(--on-primary)"
        strokeWidth="3.1"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M31.5 20.5v10.5m0 0 3.4-3.4M31.5 31l-3.4-3.4"
        stroke="var(--on-primary)"
        strokeWidth="2.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

export function BrandWordmark({ compact = false }: { compact?: boolean }) {
  if (compact) {
    return (
      <div className="sidebar-brand flex items-center gap-2.5">
        <Logo size={30} />
        <div className="sidebar-brand-copy leading-none">
          <div className="font-display text-[14px] font-bold tracking-[0.1em] text-[var(--text)]">FDMX</div>
          <div className="mt-1 text-[8px] font-semibold uppercase tracking-[0.16em] text-subtle">By Fahim</div>
        </div>
      </div>
    );
  }
  return (
    <div className="sidebar-brand flex items-center gap-3">
      <Logo size={42} />
      <div className="sidebar-brand-copy leading-tight">
        <div className="font-display text-[17px] font-bold tracking-[0.1em] text-[var(--text)]">FDMX</div>
        <div className="mt-1 text-[8.5px] font-semibold uppercase tracking-[0.14em] text-subtle">
          Fahim Download Manager
        </div>
      </div>
    </div>
  );
}
