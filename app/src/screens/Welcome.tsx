import {
  ArrowRight,
  FolderOpen,
  FlaskConical,
  FolderPlus,
  Stethoscope,
  FolderSync,
} from "lucide-react";
import { useEffect, useRef, useState } from "react";

import { Dialog } from "../components/Dialog";

import { Logo } from "../brand/Logo";
import { Kbd, StatusIcon } from "../components/primitives";
import type { ProjectPeek, RestorationSelection } from "../ipc/bindings.gen";
import { Restoration } from "./Restoration";
import { errorMessage, inTauri, ipc, onRecentChanged } from "../ipc/client";
import { LAYER_NAMES, stateLabel } from "../layout/project";
import { useUi } from "../store/ui";

function RecentRow({ p }: { p: ProjectPeek }) {
  const pushToast = useUi((s) => s.pushToast);
  const open = () => ipc.openProject(p.path).catch((e) => pushToast("critical", errorMessage(e)));
  return (
    <li>
      <button
        className={`recent-row${p.missing ? " recent-missing" : ""}`}
        onClick={open}
        disabled={p.missing}
        onContextMenu={(e) => {
          if (!inTauri()) return;
          e.preventDefault();
          ipc.contextMenu("recent", p.path).catch(() => {});
        }}
      >
        <span className="recent-name">{p.name}</span>
        <span className="recent-path mono truncate">{p.path}</span>
        <span className="recent-state">
          {p.missing ? (
            <span className="faint small">not found</span>
          ) : p.layer && p.state ? (
            <>
              <span className="small">{LAYER_NAMES[p.layer].toLowerCase()}</span>
              <StatusIcon
                status={
                  p.state === "stale"
                    ? "stale"
                    : p.state === "not_started"
                      ? "not-started"
                      : "current"
                }
                size={11}
                label={stateLabel(p.state)}
              />
            </>
          ) : (
            <>
              <span className="small">sprint 0</span>
              <StatusIcon status="approved" size={11} label="every layer approved" />
            </>
          )}
        </span>
      </button>
    </li>
  );
}

/** "Create a project here" / "already a project: open it?" (spec/09 §5.1, spec/12 M4). */
export function OfferDialog() {
  const offer = useUi((s) => s.offer);
  const setOffer = useUi((s) => s.setOffer);
  const openInit = useUi((s) => s.openInit);
  const pushToast = useUi((s) => s.pushToast);
  const primary = useRef<HTMLButtonElement>(null);
  const close = () => setOffer(null);
  const isInit = offer?.kind === "init";
  return (
    <Dialog
      open={offer !== null}
      onClose={close}
      title={isInit ? "Not a qboot project" : "Already a qboot project"}
      description={
        isInit
          ? `${offer?.path ?? ""} has no qboot.toml. Create a project here? qboot adds its files and keeps everything that is there.`
          : `${offer?.path ?? ""} is already a qboot project. Open it instead?`
      }
      width={480}
      initialFocus={primary}
    >
      <div className="dialog-actions">
        <button className="button" onClick={close}>
          Cancel
        </button>
        <button
          className="button button-primary"
          ref={primary}
          onClick={() => {
            const path = offer?.path;
            close();
            if (!path) return;
            if (isInit) {
              ipc
                .initStart(path)
                .then(openInit)
                .catch((e) => pushToast("critical", errorMessage(e)));
            } else {
              ipc.openProject(path).catch((e) => pushToast("critical", errorMessage(e)));
            }
          }}
        >
          {isInit ? "Create a project here" : "Open project"} <Kbd shortcut="Enter" />
        </button>
      </div>
    </Dialog>
  );
}

/** Welcome window (spec/09 §5.1). */
export function Welcome() {
  const open = useUi((s) => s.open);
  const pushToast = useUi((s) => s.pushToast);
  const [recent, setRecent] = useState<ProjectPeek[]>([]);
  const [restoration, setRestoration] = useState<RestorationSelection | null>(null);
  const [checkingRestore, setCheckingRestore] = useState(false);
  const [canRestore, setCanRestore] = useState(false);

  useEffect(() => {
    let live = true;
    ipc
      .restorationSupported()
      .then((supported) => live && setCanRestore(supported))
      .catch(() => {});
    ipc
      .recentProjects()
      .then((r) => live && setRecent(r))
      .catch(() => {});
    const un = onRecentChanged((r) => setRecent(r));
    return () => {
      live = false;
      un.then((f) => f()).catch(() => {});
    };
  }, []);

  return (
    <div className="welcome">
      <Logo variant="logo" height={28} />
      <h1 className="welcome-headline">Design before code</h1>
      <p className="welcome-tagline">
        qboot interviews you, draws back what it understood, and writes the specs a local model
        builds from.
      </p>
      <div className="welcome-actions">
        <button
          className="welcome-action"
          onClick={() => ipc.newProject().catch((e) => pushToast("critical", errorMessage(e)))}
        >
          <FolderPlus size={18} aria-hidden />
          <span className="welcome-action-text">
            <span>New project…</span>
            <span className="muted small">Choose a folder and answer 16 short questions</span>
          </span>
          <Kbd shortcut="mod+N" />
        </button>
        <button
          className="welcome-action"
          onClick={() => ipc.openFolder().catch((e) => pushToast("critical", errorMessage(e)))}
        >
          <FolderOpen size={18} aria-hidden />
          <span className="welcome-action-text">
            <span>Open folder…</span>
            <span className="muted small">
              Open an existing qboot project, or drop a folder here
            </span>
          </span>
          <Kbd shortcut="mod+O" />
        </button>
        {canRestore && (
          <button
            className="welcome-action"
            disabled={checkingRestore}
            onClick={async () => {
              setCheckingRestore(true);
              try {
                setRestoration(await ipc.chooseRestoration());
              } catch (e) {
                pushToast("critical", errorMessage(e));
              } finally {
                setCheckingRestore(false);
              }
            }}
          >
            <FolderSync size={18} aria-hidden />
            <span className="welcome-action-text">
              <span>{checkingRestore ? "Checking project…" : "Restore copied project"}</span>
              <span className="muted small">
                Preview repairs to a copy's permissions and empty folders
              </span>
            </span>
          </button>
        )}
        <button className="welcome-action" onClick={() => open("doctor")}>
          <Stethoscope size={18} aria-hidden />
          <span className="welcome-action-text">
            <span>Check model connection</span>
            <span className="muted small">Run Doctor against the local model server</span>
          </span>
          <Kbd shortcut="mod+D" />
        </button>
        <button
          className="welcome-action"
          onClick={() => {
            if (inTauri()) ipc.openDemo().catch((e) => pushToast("critical", errorMessage(e)));
          }}
        >
          <FlaskConical size={18} aria-hidden />
          <span className="welcome-action-text">
            <span>Open demo project</span>
            <span className="muted small">A read-only sample project midway through design</span>
          </span>
          <ArrowRight size={18} aria-hidden />
        </button>
      </div>
      {recent.length > 0 && (
        <section className="recent" aria-label="Recent projects">
          <h2 className="section-label">Recent</h2>
          <ul className="recent-list">
            {recent.map((p) => (
              <RecentRow key={p.path} p={p} />
            ))}
          </ul>
        </section>
      )}
      <p className="welcome-hints muted">
        <Kbd shortcut="mod+K" /> commands <span aria-hidden>·</span> <Kbd shortcut="?" /> help
      </p>
      {restoration && <Restoration selection={restoration} onClose={() => setRestoration(null)} />}
    </div>
  );
}
