import { expect, test, type Page } from "@playwright/test";
import { sourceDetails, sourceStates } from "../src/ipc/fixtures.gen";
import { SIZES, expectAccessible, expectNoOverflow, openDemo } from "./helpers";

const pdf = "docs/reference/reference.pdf";
const notes = "docs/reference/notes.md";
function required<T>(value: T | undefined): T {
  if (value === undefined) throw new Error("Missing source fixture");
  return value;
}
async function changeSources(page: Page, stage: string) {
  await page.evaluate((value) => {
    const mock = window.__qbootMock;
    if (!mock) throw new Error("Mock IPC missing");
    return mock.sources(value);
  }, stage);
}
async function openFile(page: Page, path: string) {
  await page.evaluate((value) => {
    const mock = window.__qbootMock;
    if (!mock) throw new Error("Mock IPC missing");
    return mock.open(value);
  }, path);
}
async function openSources(page: Page, query = "") {
  await page.goto(`/?window=demo&project=sources&model=offline${query}`);
  await page.getByRole("option", { name: "Sources", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Sources", exact: true, level: 1 })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}
async function openSource(page: Page, path: string) {
  await page.getByRole("button", { name: path, exact: true }).click();
  await expect(page.getByRole("heading", { name: path, exact: true })).toBeVisible();
}
const receipt = (page: Page) => page.locator(".sources-metadata dd").nth(1);
const goBack = (page: Page) => page.getByRole("button", { name: "Sources", exact: true }).click();

for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`Sources ${name}`, () => {
    test.use({ viewport: size });
    test("extracts a selected PDF locally with the model offline", async ({ page }) => {
      await openSources(page);
      await expect(page.getByRole("table", { name: "Document sources" })).toContainText(
        "Invalid text",
      );
      await expect(page).toHaveScreenshot(`source-list-${name}.png`);
      await expectAccessible(page);
      await expectNoOverflow(page);
      await openSource(page, pdf);
      const original = await page.locator(".sources-metadata dd").first().innerText();
      await page.getByRole("button", { name: "Extract text", exact: true }).click();
      await expect(page.getByRole("heading", { name: /Page 1.*segment/ })).toBeVisible();
      await expect(page.getByText(/Café/).first()).toBeVisible();
      await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
      await expect(page.locator(".sources-metadata dd").first()).toHaveText(original);
      const calls = await page.evaluate(() => window.__qbootMock?.calls ?? []);
      const before = required(sourceStates.before).sources;
      expect(calls.find((c) => c.cmd === "project_extract_source")?.args).toEqual({
        selection: {
          path: pdf,
          receipt: required(before.rows.find((r) => r.path === pdf)).receipt,
          inventoryHead: before.inventoryHead,
        },
      });
      expect(calls.filter((c) => c.cmd === "project_run" || c.cmd === "project_view")).toEqual([]);
      await expect(page).toHaveScreenshot(`source-pdf-${name}.png`);
      await expectAccessible(page);
      await expectNoOverflow(page);
    });

    test("retains prior text and provenance after correction and removal", async ({ page }) => {
      await openSources(page, "&sourceState=corrected");
      await openSource(page, notes);
      const current = required(
        Object.values(required(sourceDetails.corrected)).find(
          (v) => v.selection.path === notes && v.selectedIsObserved,
        ),
      );
      await page
        .getByRole("combobox", { name: "Retained version" })
        .selectOption(required(current.history[1]).receipt);
      await expect(page.getByText("Historical retained version", { exact: true })).toBeVisible();
      await expect(
        page.getByText("<script>window.sourceExecuted = true</script>", { exact: true }),
      ).toBeVisible();
      expect(
        await page.evaluate(() => (window as unknown as Record<string, unknown>).sourceExecuted),
      ).toBeUndefined();
      const old = await receipt(page).innerText();
      await changeSources(page, "removed");
      await expect(page.getByText(/Not present in the last observation/)).toBeVisible();
      await expect(receipt(page)).toHaveText(old);
      await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
      await expect(page).toHaveScreenshot(`source-removed-history-${name}.png`);
      await expectAccessible(page);
      await expectNoOverflow(page);
    });

    test("shows partial coverage and flags a completed scan extraction", async ({ page }) => {
      await openSources(page, "&sourceState=partial");
      await expect(page.getByRole("table", { name: "Document sources" })).toContainText(
        "Partial text",
      );
      await openSource(page, "docs/reference/partial.pdf");
      await expect(page.getByText(/incomplete pages?/)).toBeVisible();
      await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
      await expect(page).toHaveScreenshot(`source-partial-${name}.png`);
      await goBack(page);
      await openSource(page, "docs/reference/scan.pdf");
      await page.getByRole("button", { name: "Extract text", exact: true }).click();
      await expect(page.getByText("Text extraction needed", { exact: true })).toBeVisible();
      await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
      await expect(page).toHaveScreenshot(`source-scan-${name}.png`);
      await expectAccessible(page);
    });

    test("cancels without replacing the retained source", async ({ page }) => {
      await openSources(page, "&extract=hang");
      await openSource(page, pdf);
      const before = await receipt(page).innerText();
      await page.getByRole("button", { name: "Extract text", exact: true }).click();
      await page.getByRole("button", { name: "Cancel extraction", exact: true }).click();
      await expect(page.getByRole("alert")).toContainText("cancelled");
      await expect(receipt(page)).toHaveText(before);
      await expect(page.getByRole("button", { name: "Extract text", exact: true })).toBeEnabled();
      await expect(
        page.getByRole("button", { name: "Cancel extraction", exact: true }),
      ).toHaveCount(0);
      await expect(page).toHaveScreenshot(`source-cancel-${name}.png`);
      await expectAccessible(page);
    });

    test("shows DOCX paragraph and transcript timestamp provenance", async ({ page }) => {
      await openSources(page, "&sourceState=docx");
      await openSource(page, "docs/reference/word.docx");
      await expect(
        page.getByRole("heading", { name: /word\/document.xml.*paragraph/ }).first(),
      ).toBeVisible();
      await expect(page.getByText(/document parts?.*incomplete parts?/)).toBeVisible();
      await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
      await expect(page).toHaveScreenshot(`source-docx-${name}.png`);
      await goBack(page);
      await openSource(page, "docs/reference/call.vtt");
      await expect(page.getByRole("heading", { name: /1000–2500 ms.*line/ })).toBeVisible();
      await expect(
        page.getByText("Keep the original transcript timing.", { exact: true }),
      ).toBeVisible();
      await expect(page).toHaveScreenshot(`source-transcript-${name}.png`);
      await expectAccessible(page);
    });

    test("disables mutation for retained observations and absent workers", async ({ page }) => {
      await openSources(page, "&sourceState=retained");
      await openSource(page, pdf);
      await expect(page.getByText(/Current disk presence is unverified/)).toBeVisible();
      await expect(
        page.getByRole("button", { name: "Refresh sources", exact: true }),
      ).toBeDisabled();
      await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
      await expect(page).toHaveScreenshot(`source-readonly-${name}.png`);
      await expectAccessible(page);
      await openSources(page, "&worker=missing");
      await openSource(page, pdf);
      await expect(page.getByText(/Local text extraction is unavailable/)).toBeVisible();
      await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
      await expect(page).toHaveScreenshot(`source-worker-missing-${name}.png`);
      await expectAccessible(page);
    });

    test("failed and stale jobs cannot attach text to an old selection", async ({ page }) => {
      await openSources(page, "&extract=fail");
      await openSource(page, pdf);
      const before = await receipt(page).innerText();
      await page.getByRole("button", { name: "Extract text", exact: true }).click();
      await expect(page.getByRole("alert")).toContainText("extractor failed");
      await expect(receipt(page)).toHaveText(before);
      await openSources(page, "&extract=slow");
      await openSource(page, pdf);
      const selected = await receipt(page).innerText();
      await page.getByRole("button", { name: "Extract text", exact: true }).click();
      await expect(
        page.getByRole("button", { name: "Cancel extraction", exact: true }),
      ).toBeVisible();
      await changeSources(page, "corrected");
      await expect(page.getByRole("alert")).toContainText("history changed during extraction");
      await expect(receipt(page)).toHaveText(selected);
      await expect(page.getByText(/No text extraction is attached/)).toBeVisible();
      await expectAccessible(page);
    });

    test("legacy binary viewing uses metadata without activating Sources", async ({ page }) => {
      await openDemo(page);
      await expect(page.getByRole("option", { name: "Sources", exact: true })).toHaveCount(0);
      await openFile(page, "docs/reference.pdf");
      await expect(page.getByRole("heading", { name: "Binary document" })).toBeVisible();
      await expect(page.getByText("30 bytes", { exact: true })).toBeVisible();
      await expect(page.getByText(/private binary stream/)).toHaveCount(0);
      await page.getByRole("button", { name: "Reveal", exact: true }).click();
      expect(
        await page.evaluate(
          () => window.__qbootMock?.calls.filter((c) => c.cmd === "project_reveal").at(-1)?.args,
        ),
      ).toEqual({ path: "docs/reference.pdf" });
      await expect(page).toHaveScreenshot(`binary-metadata-${name}.png`);
      await expectAccessible(page);
    });

    test("untracked binary paths keep original-file actions in activated projects", async ({
      page,
    }) => {
      await openSources(page);
      await openFile(page, "backlog/screens/design.png");
      await expect(page.getByRole("heading", { name: "Binary document" })).toBeVisible();
      await expect(page.getByRole("button", { name: "Reveal", exact: true })).toBeVisible();
      const calls = await page.evaluate(() => window.__qbootMock?.calls ?? []);
      expect(calls.filter((call) => call.cmd === "project_source_path")).toHaveLength(0);
      expect(calls.filter((call) => call.cmd === "project_view").at(-1)?.args).toEqual({
        path: "backlog/screens/design.png",
      });
      await expectAccessible(page);
    });

    test("restored registered files show retained history without a removal claim", async ({
      page,
    }) => {
      await openSources(page, "&sourceState=managed-restored");
      await expect(page.getByRole("table", { name: "Document sources" })).toContainText(
        "Registered artefact · retained history",
      );
      await openSource(page, "docs/intake.md");
      await expect(
        page.getByText(/This path matched its registered version in the last observation/),
      ).toBeVisible();
      await expect(page.getByText(/Not present in the last observation/)).toHaveCount(0);
      await expect(
        page.getByText("Outside edit of registered intake.", { exact: true }),
      ).toBeVisible();
      await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
      await expect(page).toHaveScreenshot(`source-managed-history-${name}.png`);
      await expectAccessible(page);
    });
  });
}
