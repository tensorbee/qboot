// Browser-only IPC simulation over real Core/worker fixtures. It is imported
// solely by mock.ts; native builds use the window-scoped Rust handlers.
import { emit } from "@tauri-apps/api/event";
import type { DocumentSource, SourceCursor, SourceSelection } from "./bindings.gen";
import { sourceDetails, sourceFiles, sourceStates } from "./fixtures.gen";

const failure = (message: string) => ({ code: "knowledge.source", message });
function required<T>(value: T | undefined, message: string): T {
  if (value === undefined) throw failure(message);
  return value;
}

export function sourceMock(params: URLSearchParams) {
  const requested = params.get("sourceState") ?? "before";
  let currentStage = sourceStates[requested] ? requested : "before";
  let service = structuredClone(
    required(sourceStates[currentStage], "Source fixtures are missing."),
  );
  let cancel: (() => void) | null = null;
  const details: Record<string, Record<string, DocumentSource>> = {};
  const loadDetails = (stage: string, path?: string) => {
    if (path) details[path] = {};
    for (const [receipt, detail] of Object.entries(sourceDetails[stage] ?? {})) {
      if (path && detail.selection.path !== path) continue;
      (details[detail.selection.path] ??= {})[receipt] = detail;
    }
  };
  loadDetails(currentStage);
  const configure = () => {
    if (params.get("worker") === "missing") {
      service.workerAvailable = false;
      service.workerProblem = "This build has no prepared document worker.";
    }
  };
  configure();
  const changed = () => emit("source_service_changed", null);
  const sources = (cursor: SourceCursor | null) => {
    if (cursor && cursor.inventoryHead !== service.sources.inventoryHead)
      throw failure("Source page changed; refresh the list.");
    return structuredClone(service);
  };
  const source = (selection: SourceSelection) => {
    if (selection.inventoryHead !== service.sources.inventoryHead)
      throw failure("Selected source observation changed; refresh the list.");
    if (!["ready", "retained"].includes(service.sources.state))
      throw failure("Document observation is paused.");
    const template = details[selection.path]?.[selection.receipt];
    if (!template || template.selection.path !== selection.path)
      throw failure("This retained source version does not exist.");
    const result = structuredClone(template);
    const row = service.sources.rows.find((r) => r.path === selection.path);
    result.state = service.sources.state;
    result.selection = structuredClone(selection);
    result.observedPresent = !!row?.observedPresent;
    result.managedCurrent = !!row?.managedCurrent;
    result.selectedIsObserved =
      !result.managedCurrent && result.observedPresent && row?.receipt === selection.receipt;
    result.canExtract =
      template.canExtract && result.selectedIsObserved && service.sources.state === "ready";
    return result;
  };
  const sourcePath = (path: string) => {
    const row = service.sources.rows.find((r) => r.path === path);
    if (!row) throw failure("No retained document exists at this path.");
    if (row.managedCurrent)
      throw failure(
        "This path matched its registered version; earlier retained input is available in Sources.",
      );
    return source({ path, receipt: row.receipt, inventoryHead: service.sources.inventoryHead });
  };
  const change = async (stage: string) => {
    if (!sourceStates[stage]) throw failure("Unknown source fixture state.");
    const after = sourceStates[stage];
    if (stage === "corrected" || stage === "removed") {
      const notes = "docs/reference/notes.md";
      service.sources.rows = service.sources.rows.map((row) =>
        row.path !== notes
          ? row
          : stage === "corrected"
            ? structuredClone(
                required(
                  after.sources.rows.find((r) => r.path === notes),
                  "Corrected note fixture missing.",
                ),
              )
            : { ...row, observedPresent: false, status: null, problem: null, managedEdit: false },
      );
      service.sources.inventoryHead = after.sources.inventoryHead;
      service.sources.captureHead = after.sources.captureHead;
      if (stage === "corrected") loadDetails(stage, notes);
    } else {
      service = structuredClone(after);
      loadDetails(stage);
    }
    currentStage = stage;
    configure();
    if (stage === "corrected" || stage === "removed")
      await emit("engine", {
        type: "file_changed",
        path: "docs/reference/notes.md",
        origin: "external",
      });
    await emit("engine", { type: "documents_changed" });
  };
  const extract = async (selection: SourceSelection) => {
    const detail = source(selection);
    if (!detail.canExtract || !service.workerAvailable || service.extractionRunning)
      throw failure("This source cannot be extracted in its current state.");
    service.extractionRunning = true;
    await changed();
    await new Promise<null>((resolve, reject) => {
      let timer: ReturnType<typeof setTimeout> | undefined = undefined;
      cancel = () => {
        clearTimeout(timer);
        service.extractionRunning = false;
        cancel = null;
        void changed();
        reject(failure("Document extraction was cancelled; retained evidence is unchanged."));
      };
      if (params.get("extract") === "hang") return;
      timer = setTimeout(
        () => {
          cancel = null;
          service.extractionRunning = false;
          if (service.sources.inventoryHead !== selection.inventoryHead) {
            void changed();
            reject(failure("Document history changed during extraction; no result was attached."));
            return;
          }
          if (params.get("extract") === "fail") {
            void changed();
            reject(failure("The local extractor failed; retained evidence is unchanged."));
            return;
          }
          const stage = selection.path.endsWith("reference.pdf")
            ? "pdf"
            : selection.path.endsWith("word.docx")
              ? "docx"
              : selection.path.endsWith("partial.pdf")
                ? "partial"
                : "scan";
          const after = sourceStates[stage];
          const row = after?.sources.rows.find((r) => r.path === selection.path);
          if (!after || !row) {
            void changed();
            reject(failure("Extraction result fixture missing."));
            return;
          }
          loadDetails(stage, selection.path);
          service.sources.rows = service.sources.rows.map((r) =>
            r.path === row.path ? structuredClone(row) : r,
          );
          service.sources.inventoryHead = after.sources.inventoryHead;
          service.sources.captureHead = after.sources.captureHead;
          void emit("engine", { type: "documents_changed" });
          void changed();
          resolve(null);
        },
        params.get("extract") === "slow" ? 1000 : 200,
      );
    });
  };
  return {
    sources,
    source,
    sourcePath,
    extract,
    change,
    viewFile: (path: string) => {
      const view = sourceFiles[currentStage]?.[path];
      if (!view) throw failure("No readable current text view exists at this path.");
      return structuredClone(view);
    },
    cancel: () => {
      cancel?.();
      return null;
    },
    refresh: async () => {
      if (service.sources.state === "retained" || service.sources.state === "inactive")
        throw failure("This project is read-only or inactive.");
      if (service.sources.state === "paused") await change("before");
      else await emit("engine", { type: "documents_changed" });
      return null;
    },
  };
}
