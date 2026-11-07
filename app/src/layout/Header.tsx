import { Logo } from "../brand/Logo";
import { Badge, Kbd, StatusIcon, type Status } from "../components/primitives";
import { Tooltip } from "../components/Tooltip";
import { ThemeSwitcher } from "../components/ThemeSwitcher";
import type { Health, ModelStatus, ProjectView } from "../ipc/bindings.gen";
import { inTauri } from "../ipc/client";
import { contextShort } from "../lib/format";
import type { LayoutMode } from "../lib/layout";
import { useUi, type NavItem } from "../store/ui";
import { LAYER_CODES, LAYERS, itemName, itemStatus, layerDetail } from "./project";

const STEPS: NavItem[] = [...LAYERS, "sprint0"];

function stepTooltip(view: ProjectView, item: NavItem): string {
  if (item === "sprint0") return `Sprint 0 · ${view.project.sprint0Ready ? "ready" : "not ready"}`;
  if (item === "home" || item === "calls" || item === "sources") return itemName(item);
  return `${itemName(item)} · ${layerDetail(view, item)}`;
}

/** The rest of the accessible name after the visible label. */
function hiddenName(label: string | null, full: string): string {
  if (!label) return full;
  return full.startsWith(label) ? full.slice(label.length) : ` · ${full}`;
}

/** Layer stepper (spec/09 §3.4): names ≥ 1360 px, codes ≥ 1100 px, icons below. */
function Stepper({ view, mode }: { view: ProjectView; mode: LayoutMode }) {
  const select = useUi((s) => s.select);
  const setFocus = useUi((s) => s.setFocus);
  // A step that was just approved animates to `good` once (spec/09 §5.9).
  const fresh = useUi((s) => s.justApproved);
  return (
    <ol className="stepper" aria-label="Layers">
      {STEPS.map((item, i) => {
        const status = itemStatus(view, item) ?? "not-started";
        const label =
          mode === "wide"
            ? itemName(item)
            : mode === "rail"
              ? item === "sprint0"
                ? "S0"
                : LAYER_CODES[item as keyof typeof LAYER_CODES]
              : null;
        return (
          <li key={item} className="stepper-item">
            <Tooltip content={stepTooltip(view, item)}>
              <button
                className={`step step-${status}${fresh === item ? " step-just-approved" : ""}`}
                aria-current={status === "current" ? "step" : undefined}
                onClick={() => {
                  select(item);
                  setFocus("sidebar");
                }}
              >
                {/* Workflow order: the layers are a sequence, so they are numbered. */}
                <span className="step-index" aria-hidden>
                  {i + 1}
                </span>
                {/* The accessible name starts with the visible text (WCAG 2.5.3). */}
                {label && <span className="step-label">{label}</span>}
                <StatusIcon status={status} size={12} label="" />
                <span className="visually-hidden">
                  {hiddenName(label, stepTooltip(view, item))}
                </span>
              </button>
            </Tooltip>
          </li>
        );
      })}
    </ol>
  );
}

const HEALTH: Record<Health, [Status, string]> = {
  unknown: ["not-started", "checking"],
  online: ["online", "online"],
  offline: ["offline", "offline"],
  busy: ["progress", "busy"],
};

/** Model status box (spec/09 §3.4): live from Rust; click opens Doctor. */
export function ModelPill({ status }: { status: ModelStatus | null }) {
  const open = useUi((s) => s.open);
  const [marker, word] = HEALTH[status?.health ?? "unknown"];
  const speed = status?.tokensPerSecond != null ? ` ${Math.round(status.tokensPerSecond)} T/S` : "";
  const text = status ? `${status.name} ${contextShort(status.contextTokens)}${speed}` : "Model";
  return (
    <Tooltip content={status?.detail ?? "Checking the model server…"}>
      <button
        className={`model-pill model-${status?.health ?? "unknown"}`}
        onClick={() => open("doctor")}
        aria-label={`Model ${word}: ${text}. Open Doctor`}
      >
        <StatusIcon status={marker} size={10} label="" />
        <span className="truncate">{text}</span>
      </button>
    </Tooltip>
  );
}

export function Header({
  view,
  mode,
  demo,
}: {
  view: ProjectView | null;
  mode: LayoutMode;
  demo: boolean;
}) {
  const open = useUi((s) => s.open);
  const platform = useUi((s) => s.boot?.platform);
  const model = useUi((s) => s.model);
  // Leave room for the macOS traffic lights (overlay title bar, spec/09 §3.1).
  const inset = platform === "macos" && (inTauri() || import.meta.env.MODE !== "production");
  return (
    <header className={`header${inset ? " header-inset" : ""}`} data-tauri-drag-region>
      <div className="header-left" data-tauri-drag-region>
        <Logo variant="logo" height={20} />
        {view && (
          <span className="header-project" data-tauri-drag-region>
            {view.project.name}
          </span>
        )}
        {demo && <Badge tone="accent">DEMO</Badge>}
      </div>
      <div className="header-center" data-tauri-drag-region>
        {view && <Stepper view={view} mode={mode} />}
      </div>
      <div className="header-right" data-tauri-drag-region>
        <ThemeSwitcher />
        <ModelPill status={model} />
        <button className="button button-ghost palette-button" onClick={() => open("palette")}>
          <span className="visually-hidden">Command palette</span>
          <Kbd shortcut="mod+K" />
        </button>
      </div>
    </header>
  );
}
