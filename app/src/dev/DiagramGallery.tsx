// Development-only gallery of every qboot-diagram fixture (spec/12 M6):
// `/dev/diagrams` in `pnpm -C app dev` and the e2e build. Never in the
// production bundle (loaded only when MODE !== "production").

import { useEffect, useState } from "react";
import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";

import { Badge } from "../components/primitives";
import { DiagramScene } from "../diagram/DiagramScene";
import { diagramGallery } from "../ipc/fixtures.gen";
import { useUi } from "../store/ui";

declare global {
  interface Window {
    /** `?bench=<fixture>`: SVG render times of one scene, in ms (p50 is the mean). */
    __diagramBench?: { runs: number[]; p50: number; max: number; items: number };
  }
}

/** Render one scene repeatedly into a detached root and time each render. */
function useBench(name: string | null) {
  useEffect(() => {
    const entry = diagramGallery.find((d) => d.name === name);
    if (!entry) return;
    const host = document.createElement("div");
    document.body.appendChild(host);
    const root = createRoot(host);
    // The full drawing (max fixtures carry it), else the fitted scene.
    const scene = entry.full ?? entry.scene;
    const runs: number[] = [];
    const t0 = performance.now();
    for (let i = 0; i < 30; i++) {
      const t = performance.now();
      // A fresh copy each time, so memoisation cannot skip the work.
      flushSync(() => root.render(<DiagramScene key={i} scene={structuredClone(scene)} />));
      // Include the browser's style and layout work, not just React's.
      host.querySelector("svg")?.getBBox();
      void host.offsetHeight;
      runs.push(performance.now() - t);
    }
    const avg = (performance.now() - t0) / runs.length;
    root.unmount();
    host.remove();
    const sorted = [...runs].sort((a, b) => a - b);
    window.__diagramBench = {
      runs,
      p50: avg,
      max: sorted[sorted.length - 1] ?? 0,
      items: scene.items.length,
    };
  }, [name]);
}

export function DiagramGallery() {
  const theme = useUi((s) => s.theme);
  const [selected, setSelected] = useState<string | null>(null);
  const [text, setText] = useState(false);
  const params = new URLSearchParams(location.search);
  const only = params.get("only");
  useBench(params.get("bench"));
  const entries = diagramGallery.filter((d) => !only || d.name === only);
  return (
    <main className="gallery" aria-label="Diagram gallery">
      <header className="gallery-head">
        <h1>Diagram gallery</h1>
        <span className="faint small mono">
          dev only · {entries.length} fixtures · {theme}
        </span>
        <div className="gallery-actions">
          <button
            className="button button-ghost"
            aria-pressed={text}
            onClick={() => setText(!text)}
          >
            {text ? "Show drawings" : "Show text"}
          </button>
          <button
            className="button button-ghost"
            onClick={() =>
              useUi
                .getState()
                .setTheme(theme === "tensorbee-light" ? "tensorbee-dark" : "tensorbee-light")
            }
          >
            Toggle theme
          </button>
        </div>
      </header>
      {entries.map((d) => (
        <section
          key={d.name}
          className="gallery-item card"
          aria-label={d.name}
          data-fixture={d.name}
        >
          <header className="card-title">
            <h3>{d.name}</h3>
            <span className="gallery-meta">
              <Badge>{d.kind}</Badge>
              <Badge tone={d.scene.form === "full" ? "neutral" : "warning"}>{d.scene.form}</Badge>
              <span className="faint small mono">
                {d.scene.width}×{d.scene.height}
              </span>
            </span>
          </header>
          <div className="card-body gallery-body">
            {d.scene.note && <p className="muted small">{d.scene.note}</p>}
            {text ? (
              <pre className="gallery-text selectable">{d.text}</pre>
            ) : (
              <DiagramScene scene={d.scene} selected={selected} onSelect={setSelected} />
            )}
            {selected && !text && <p className="faint small mono">selected {selected}</p>}
          </div>
        </section>
      ))}
    </main>
  );
}
