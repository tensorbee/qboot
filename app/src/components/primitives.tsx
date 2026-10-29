// Small presentational components (spec/09 §6).

import { Loader, RotateCcw } from "lucide-react";
import type { ReactNode, SVGProps } from "react";

import { shortcutLabel } from "../lib/keys";

export type Status =
  | "approved"
  | "failed"
  | "open"
  | "progress"
  | "not-started"
  | "current"
  | "stale"
  | "online"
  | "offline";

type Shape = "square" | "check" | "cross" | "diamond" | "solid" | "spinner" | "stale";

const STATUS: Record<Status, { shape: Shape; tone: string; label: string }> = {
  approved: { shape: "check", tone: "good", label: "approved" },
  failed: { shape: "cross", tone: "critical", label: "failed" },
  open: { shape: "diamond", tone: "warning", label: "open question" },
  progress: { shape: "spinner", tone: "info", label: "in progress" },
  "not-started": { shape: "square", tone: "faint", label: "not started" },
  current: { shape: "solid", tone: "accent", label: "current" },
  stale: { shape: "stale", tone: "warning", label: "stale" },
  online: { shape: "solid", tone: "good", label: "online" },
  offline: { shape: "solid", tone: "critical", label: "offline" },
};

/** Sharp-cornered status markers (spec/09 §2.6): no rounded joins or caps. */
function Marker({
  shape,
  size,
  ...rest
}: { shape: Shape; size: number } & SVGProps<SVGSVGElement>) {
  const common = {
    width: size,
    height: size,
    viewBox: "0 0 16 16",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.75,
    strokeLinejoin: "miter" as const,
    strokeLinecap: "square" as const,
    ...rest,
  };
  switch (shape) {
    case "square":
      return (
        <svg {...common}>
          <rect x="2.5" y="2.5" width="11" height="11" />
        </svg>
      );
    case "check":
      return (
        <svg {...common}>
          <rect x="2.5" y="2.5" width="11" height="11" />
          <path d="M5.25 8.25 7.25 10.25 10.75 5.75" />
        </svg>
      );
    case "cross":
      return (
        <svg {...common}>
          <rect x="2.5" y="2.5" width="11" height="11" />
          <path d="M5.75 5.75 10.25 10.25M10.25 5.75 5.75 10.25" />
        </svg>
      );
    case "diamond":
      return (
        <svg {...common}>
          <path d="M8 1.75 14.25 8 8 14.25 1.75 8Z" fill="currentColor" stroke="none" />
        </svg>
      );
    case "solid":
      return (
        <svg {...common}>
          <rect x="2.5" y="2.5" width="11" height="11" fill="currentColor" />
        </svg>
      );
    default:
      return null;
  }
}

/** Status always pairs colour with a shape and an accessible word (spec/09 §2.6). */
export function StatusIcon({
  status,
  size = 16,
  label,
}: {
  status: Status;
  size?: number;
  label?: string;
}) {
  const { shape, tone, label: fallback } = STATUS[status];
  // `label=""` marks the icon decorative: the status is already in nearby text.
  const a11y =
    label === ""
      ? { "aria-hidden": true as const }
      : { role: "img", "aria-label": label ?? fallback };
  const className = `status-icon tone-${tone}${shape === "spinner" ? " spinner" : ""}`;
  if (shape === "spinner")
    return <Loader className={className} size={size} strokeWidth={2} {...a11y} />;
  if (shape === "stale")
    return <RotateCcw className={className} size={size} strokeWidth={2} {...a11y} />;
  return <Marker shape={shape} size={size} className={className} {...a11y} />;
}

/** A shape in a tone, for marks that are not a status (gutters, findings). */
export function Glyph({
  shape,
  tone,
  size = 12,
  label,
}: {
  shape: "square" | "check" | "cross" | "diamond" | "solid";
  tone: Tone | "faint";
  size?: number;
  label: string;
}) {
  const a11y =
    label === "" ? { "aria-hidden": true as const } : { role: "img", "aria-label": label };
  return <Marker shape={shape} size={size} className={`status-icon tone-${tone}`} {...a11y} />;
}

export function Kbd({ shortcut }: { shortcut: string }) {
  return <kbd className="kbd">{shortcutLabel(shortcut)}</kbd>;
}

export type Tone = "accent" | "good" | "warning" | "critical" | "info" | "neutral";

export function Badge({ tone = "neutral", children }: { tone?: Tone; children: ReactNode }) {
  return <span className={`badge badge-${tone}`}>{children}</span>;
}

export function Card({
  title,
  badge,
  accent,
  children,
  className,
}: {
  title: string;
  badge?: ReactNode;
  accent?: boolean;
  children: ReactNode;
  className?: string;
}) {
  return (
    <section
      className={`card${accent ? " card-accent" : ""}${className ? ` ${className}` : ""}`}
      aria-label={title}
    >
      <header className="card-title">
        <h3>{title}</h3>
        {badge}
      </header>
      <div className="card-body">{children}</div>
    </section>
  );
}

/** Title-block metadata: mono cells divided by rules, right of a pane title. */
export function TitleMeta({ cells }: { cells: string[] }) {
  return (
    <ul className="title-meta" aria-label="Details">
      {cells.map((c) => (
        <li key={c}>{c}</li>
      ))}
    </ul>
  );
}

export function SectionLabel({ children }: { children: ReactNode }) {
  return <div className="section-label">{children}</div>;
}

/** 10-segment coverage bar: confirmed / assumed / unknown (spec/09 §6). */
export function CoverageBar({
  confirmed,
  assumed,
  unknown,
}: {
  confirmed: number;
  assumed: number;
  unknown: number;
}) {
  const total = confirmed + assumed + unknown;
  const scale = (n: number) => (total === 0 ? 0 : Math.round((n * 10) / total));
  const c = scale(confirmed);
  const a = Math.min(scale(assumed), 10 - c);
  const segments = [...Array(10)].map((_, i) => (i < c ? "good" : i < c + a ? "warning" : "empty"));
  return (
    <span
      className="coverage-bar"
      role="img"
      aria-label={`coverage: ${confirmed} confirmed, ${assumed} assumed, ${unknown} unknown`}
    >
      {segments.map((tone, i) => (
        <span key={i} className={`coverage-seg seg-${tone}`} />
      ))}
    </span>
  );
}
