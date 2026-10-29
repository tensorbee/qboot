import { expect, test, type Page } from "@playwright/test";

import { SIZES, expectAccessible, openDemo } from "./helpers";

// M3: files, viewers, the error view, G11 banners, gates and read-only windows
// (spec/12 M3, spec/09 §5.9, §5.14, §9).

async function openVariant(page: Page, variant: string) {
  await page.goto(`/?window=demo&project=${variant}`);
  await expect(page.getByRole("main")).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}

const tree = (page: Page) => page.getByRole("tree", { name: "Files" });

for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`${name} ${size.width}×${size.height}`, () => {
    test.use({ viewport: size });
    // The narrow layout hides the Files section behind the rail; open files from Home links.
    const wide = size.width >= 1360;

    test("markdown viewer", async ({ page }) => {
      await openDemo(page);
      if (wide)
        await tree(page)
          .getByRole("treeitem", { name: /^vision\.md/ })
          .click();
      else await openFileFromStore(page, "docs/vision.md");
      await expect(page.getByRole("heading", { name: /Vision — doc-approvals/ })).toBeVisible();
      await expect(page.getByLabel("traces R-VIS-001").first()).toBeVisible();
      await expect(page).toHaveScreenshot(`viewer-markdown-${name}.png`);
      await expectAccessible(page);
    });

    test("toml viewer", async ({ page }) => {
      await openDemo(page);
      await openFileFromStore(page, "docs/requirements.toml");
      await expect(page.getByRole("list", { name: "File contents" })).toContainText("R-VIS-001");
      await expect(page).toHaveScreenshot(`viewer-toml-${name}.png`);
    });

    test("error view", async ({ page }) => {
      await openVariant(page, "broken");
      await expect(page.getByRole("region", { name: "Problems" })).toBeVisible();
      await page
        .getByRole("button", { name: "docs/interview/architecture/round-03.md:22" })
        .click();
      const alert = page.getByRole("alert").filter({ hasText: "Line 22" });
      await expect(alert).toContainText("unknown marker `qboot:anser`");
      await expect(alert).toContainText("store.parse.unknown_marker");
      await expect(page.locator(".source-line-hit")).toContainText("qboot:anser id=Q-ARC-015");
      await expect(page).toHaveScreenshot(`error-view-${name}.png`);
      await expectAccessible(page);
    });

    test("stale layer with impact list", async ({ page }) => {
      await openVariant(page, "stale");
      await expect(page.getByRole("region", { name: "Vision changed" })).toContainText(
        "docs/vision.md",
      );
      const stale = page.getByRole("region", { name: "Architecture is stale" });
      await stale.getByRole("button", { name: "Show impact list" }).click();
      await expect(
        stale.getByRole("list", { name: "Impact list" }).getByRole("listitem"),
      ).toHaveCount(4);
      await expect(page).toHaveScreenshot(`stale-${name}.png`);
      await expectAccessible(page);
    });

    test("read-only window", async ({ page }) => {
      await openVariant(page, "locked");
      await expect(
        page.getByRole("status").filter({ hasText: "This window is read-only" }),
      ).toBeVisible();
      // No Mark reviewed in a read-only window.
      await expect(page.getByRole("button", { name: "Mark reviewed" })).toHaveCount(0);
      await expect(page).toHaveScreenshot(`read-only-${name}.png`);
    });

    test("gate report", async ({ page }) => {
      await openVariant(page, "stale");
      await page.evaluate(() => window.__qbootMock?.menu("check_gates"));
      const sheet = page.getByRole("dialog", { name: "Check gates" });
      await expect(sheet).toContainText("2 problems");
      await expect(sheet.getByRole("button", { name: /Done/ })).toBeFocused();
      await expect(page).toHaveScreenshot(`gates-${name}.png`);
      await expectAccessible(page);
    });
  });
}

/** Open a file the way a sidebar click does (works in every layout). */
async function openFileFromStore(page: Page, path: string) {
  await page.evaluate((p) => {
    const mock = window.__qbootMock;
    if (!mock) throw new Error("mock IPC missing");
    return mock.open(p);
  }, path);
}

test.describe("behaviour", () => {
  test.use({ viewport: SIZES.large });

  test("the Files tree works from the keyboard", async ({ page }) => {
    await openDemo(page);
    const docs = tree(page).getByRole("treeitem", { name: "docs" });
    await docs.focus();
    await page.keyboard.press("ArrowDown"); // docs/diagrams (collapsed)
    await page.keyboard.press("ArrowRight"); // expand it
    await expect(tree(page).getByRole("treeitem", { name: "diagrams" })).toHaveAttribute(
      "aria-expanded",
      "true",
    );
    await page.keyboard.press("ArrowDown"); // vision folder
    await page.keyboard.press("ArrowRight");
    await page.keyboard.press("ArrowDown"); // context.json
    await page.keyboard.press("Enter");
    await expect(page.getByRole("list", { name: "File contents" })).toContainText(
      '"kind": "graph"',
    );
    // Esc in the viewer returns to Home.
    await page.getByRole("list", { name: "File contents" }).click();
    await page.keyboard.press("Escape");
    await expect(page.getByRole("main", { name: "Home" })).toBeVisible();
  });

  test("Mark reviewed rechecks the stale layer", async ({ page }) => {
    await openVariant(page, "stale");
    await page.getByRole("button", { name: "Mark reviewed" }).click();
    await expect(page.getByRole("region", { name: "Architecture is stale" })).toHaveCount(0);
    await expect(
      page.getByRole("status").filter({ hasText: "Architecture is back in review" }),
    ).toBeVisible();
    const calls = await page.evaluate(() =>
      window.__qbootMock?.calls.filter((c) => c.cmd === "project_run").map((c) => c.args),
    );
    expect(calls).toEqual([{ command: { type: "recheck", layer: "architecture" } }]);
  });

  test("an external edit of the open file reloads it with a toast", async ({ page }) => {
    await openDemo(page);
    await openFileFromStore(page, "docs/vision.md");
    await expect(page.getByRole("heading", { name: /Vision — doc-approvals/ })).toBeVisible();
    const before = await page.evaluate(
      () => window.__qbootMock?.calls.filter((c) => c.cmd === "project_view").length,
    );
    await page.evaluate(() =>
      window.__qbootMock?.emit("engine", {
        type: "file_changed",
        path: "docs/vision.md",
        origin: "external",
      }),
    );
    await expect(
      page.getByRole("status").filter({ hasText: "docs/vision.md changed on disk; reloaded" }),
    ).toBeVisible();
    await expect
      .poll(() =>
        page.evaluate(
          () => window.__qbootMock?.calls.filter((c) => c.cmd === "project_view").length,
        ),
      )
      .toBe((before ?? 0) + 1);
  });

  test("a layer moving after an edit is announced", async ({ page }) => {
    await openDemo(page);
    await page.evaluate(() =>
      window.__qbootMock?.emit("engine", {
        type: "state_changed",
        layer: "vision",
        from: "approved",
        to: "review",
      }),
    );
    await expect(
      page.getByRole("status").filter({ hasText: "Vision changed after approval; back in review" }),
    ).toBeVisible();
  });

  test("a settings field edited on disk while typing asks how to merge", async ({ page }) => {
    await openDemo(page);
    await page.keyboard.press("ControlOrMeta+,");
    const settings = page.getByRole("dialog", { name: "Settings" });
    const model = settings.getByRole("textbox", { name: "Model", exact: true });
    await model.fill("qwen-mine");
    // Someone edits config.toml: the saved model changes underneath the draft.
    await page.evaluate(() => {
      const mock = window.__qbootMock;
      if (!mock) throw new Error("mock IPC missing");
      return mock.externalSetting("model.name", "qwen-theirs");
    });
    const merge = page.getByRole("dialog", { name: "Changed on disk" });
    await expect(merge).toContainText("Model was changed in ~/.config/qboot/config.toml");
    await merge.getByRole("button", { name: "View diff" }).click();
    await expect(merge.getByLabel("Difference")).toContainText("− qwen-theirs (on disk)");
    await expect(page).toHaveScreenshot("merge-dialog.png");
    await expectAccessible(page);
    await merge.getByRole("button", { name: "Keep mine" }).click();
    await expect(model).toHaveValue("qwen-mine");
    await model.fill("qwen-mine2");
    await page.evaluate(() => window.__qbootMock?.externalSetting("model.name", "qwen-again"));
    await page
      .getByRole("dialog", { name: "Changed on disk" })
      .getByRole("button", { name: "Take theirs" })
      .click();
    await expect(model).toHaveValue("qwen-again");
  });

  test("Welcome lists recent projects and forgets one", async ({ page }) => {
    await page.goto("/?window=welcome");
    const recent = page.getByRole("region", { name: "Recent projects" });
    await expect(recent.getByRole("button")).toHaveCount(3);
    await expect(recent.getByRole("button", { name: /prototype/ })).toBeDisabled();
    await recent.getByRole("button", { name: /doc-approvals/ }).click();
    const calls = await page.evaluate(() => window.__qbootMock?.calls.map((c) => c.cmd));
    expect(calls).toContain("open_project_path");
  });
});
