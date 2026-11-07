import { act, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import type { DocumentSource } from "../src/ipc/bindings.gen";
import { ipc } from "../src/ipc/client";
import {
  demoFiles,
  sourceDetails,
  sourceStates,
  sourceFiles,
  sourcesBoot,
} from "../src/ipc/fixtures.gen";
import { Sources } from "../src/screens/Sources";
import { useUi } from "../src/store/ui";

const initial = useUi.getState();
function required<T>(value: T | undefined): T {
  if (value === undefined) throw new Error("Missing core source fixture");
  return value;
}
const pdf = "docs/reference/reference.pdf";
const notes = "docs/reference/notes.md";
const detail = (stage: string, path: string): DocumentSource => {
  const value = Object.values(sourceDetails[stage] ?? {}).find(
    (v) => v.selection.path === path && v.selectedIsObserved,
  );
  if (!value) throw new Error(`Missing ${stage}/${path} core fixture`);
  return structuredClone(value);
};
beforeEach(() => {
  useUi.setState({ ...initial, boot: sourcesBoot }, true);
  vi.spyOn(ipc, "sources").mockResolvedValue(structuredClone(required(sourceStates.before)));
});
afterEach(() => vi.restoreAllMocks());

it("keeps cancellation available if a running file switches to metadata fallback", async () => {
  let fail: (error: unknown) => void = () => {};
  const pending = new Promise<null>((_resolve, reject) => {
    fail = reject;
  });
  vi.spyOn(ipc, "sourcePath")
    .mockResolvedValueOnce(detail("before", pdf))
    .mockRejectedValue({ message: "Observation changed" });
  vi.spyOn(ipc, "viewFile").mockResolvedValue(required(sourceFiles.before?.[pdf]));
  vi.spyOn(ipc, "extractSource").mockReturnValue(pending);
  const cancel = vi.spyOn(ipc, "cancelSourceExtraction").mockResolvedValue(null);
  render(<Sources initialPath={pdf} />);
  fireEvent.click(await screen.findByRole("button", { name: "Extract text" }));
  act(() => useUi.getState().bumpSources());
  expect(await screen.findByRole("heading", { name: "Binary document" })).toBeInstanceOf(
    HTMLElement,
  );
  fireEvent.click(screen.getByRole("button", { name: "Cancel extraction" }));
  expect(cancel).toHaveBeenCalledTimes(1);
  await act(async () => {
    fail({ message: "Cancelled" });
    await pending.catch(() => {});
  });
});

it("does not reopen a document when extraction finishes after returning to the list", async () => {
  let finish: (value: null) => void = () => {};
  const pending = new Promise<null>((resolve) => {
    finish = resolve;
  });
  vi.spyOn(ipc, "source").mockResolvedValue(detail("before", pdf));
  vi.spyOn(ipc, "sourcePath").mockResolvedValue(detail("before", pdf));
  vi.spyOn(ipc, "extractSource").mockReturnValue(pending);
  render(<Sources />);
  fireEvent.click(await screen.findByRole("button", { name: pdf }));
  fireEvent.click(await screen.findByRole("button", { name: "Extract text" }));
  fireEvent.click(screen.getByRole("button", { name: "Sources" }));
  await act(async () => {
    finish(null);
    await pending;
  });
  await waitFor(() => expect(ipc.sources).toHaveBeenCalledTimes(2));
  expect(screen.queryByRole("heading", { name: pdf })).toBeNull();
  expect(screen.getByRole("table", { name: "Document sources" })).toBeInstanceOf(HTMLElement);
});

it("keeps binary metadata and original-file actions available when source lookup has no retained version", async () => {
  const path = "docs/reference.pdf";
  const metadata = demoFiles[path];
  if (!metadata) throw new Error("Missing real binary metadata fixture");
  vi.spyOn(ipc, "sourcePath").mockRejectedValue({
    message: "No retained document version exists at this path.",
  });
  vi.spyOn(ipc, "viewFile").mockResolvedValue(metadata);
  render(<Sources initialPath={path} />);
  expect(await screen.findByRole("heading", { name: "Binary document" })).toBeInstanceOf(
    HTMLElement,
  );
  expect(screen.getByRole("button", { name: /Open in editor/ })).toBeInstanceOf(HTMLElement);
  expect(screen.getByRole("button", { name: "Reveal" })).toBeInstanceOf(HTMLElement);
  expect(ipc.viewFile).toHaveBeenCalledWith(path);
});

it("keeps source preview text escaped and submits the exact displayed receipt and head", async () => {
  const viewed = detail("before", pdf);
  vi.spyOn(ipc, "source").mockResolvedValue(viewed);
  vi.spyOn(ipc, "sourcePath").mockResolvedValue(viewed);
  const extract = vi
    .spyOn(ipc, "extractSource")
    .mockRejectedValue({ message: "Selected observation changed" });
  render(<Sources />);
  fireEvent.click(await screen.findByRole("button", { name: pdf }));
  fireEvent.click(await screen.findByRole("button", { name: "Extract text" }));
  await waitFor(() => expect(extract).toHaveBeenCalledWith(viewed.selection));
  expect((await screen.findByRole("alert")).textContent).toContain("Selected observation changed");
});

it("ignores a late result from a previously selected path", async () => {
  let finish: (value: DocumentSource) => void = () => {};
  const pending = new Promise<DocumentSource>((resolve) => {
    finish = resolve;
  });
  const a = detail("before", notes);
  const b = detail("before", pdf);
  vi.spyOn(ipc, "sourcePath").mockImplementation((path) =>
    path === notes ? pending : Promise.resolve(b),
  );
  const view = render(<Sources initialPath={notes} />);
  await waitFor(() => expect(ipc.sourcePath).toHaveBeenCalledWith(notes));
  view.rerender(<Sources initialPath={pdf} />);
  expect(await screen.findByRole("heading", { name: pdf })).toBeInstanceOf(HTMLElement);
  await act(async () => {
    finish(a);
    await pending;
  });
  expect(screen.getByRole("heading", { name: pdf })).toBeInstanceOf(HTMLElement);
  expect(screen.queryByRole("heading", { name: notes })).toBeNull();
});

it("renders retained text as text rather than executable markup", async () => {
  vi.spyOn(ipc, "sourcePath").mockResolvedValue(detail("before", notes));
  render(<Sources initialPath={notes} />);
  expect(await screen.findByText("<script>window.sourceExecuted = true</script>")).toBeInstanceOf(
    HTMLElement,
  );
  expect(document.querySelector("script")).toBeNull();
});

it("offers no extraction without the bundled worker", async () => {
  vi.mocked(ipc.sources).mockResolvedValue({
    ...structuredClone(required(sourceStates.before)),
    workerAvailable: false,
    workerProblem: "Worker missing",
  });
  vi.spyOn(ipc, "sourcePath").mockResolvedValue(detail("before", pdf));
  render(<Sources initialPath={pdf} />);
  expect(await screen.findByRole("heading", { name: pdf })).toBeInstanceOf(HTMLElement);
  expect(screen.queryByRole("button", { name: "Extract text" })).toBeNull();
  expect(screen.getByText(/Worker missing/)).toBeInstanceOf(HTMLElement);
});

it("keeps retained observations read-only and exposes no current extraction action", async () => {
  vi.mocked(ipc.sources).mockResolvedValue(structuredClone(required(sourceStates.retained)));
  const viewed = detail("retained", pdf);
  vi.spyOn(ipc, "sourcePath").mockResolvedValue(viewed);
  useUi.setState({ boot: { ...sourcesBoot, readOnly: true } });
  render(<Sources initialPath={pdf} />);
  expect(await screen.findByRole("heading", { name: pdf })).toBeInstanceOf(HTMLElement);
  expect(screen.getByText(/Current disk presence is unverified/)).toBeInstanceOf(HTMLElement);
  expect(screen.getByRole("button", { name: "Refresh sources" })).toHaveProperty("disabled", true);
  expect(screen.queryByRole("button", { name: "Extract text" })).toBeNull();
});
