import { expect, test, type Page } from "@playwright/test";

import { SIZES, expectAccessible } from "./helpers";

// M4: the init wizard (spec/09 §5.5, spec/12 M4 acceptance).

async function openWizard(page: Page, query = "") {
  await page.goto(`/?window=welcome&init=1${query}`);
  await expect(page.getByRole("region", { name: "New project" })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}

const rail = (page: Page) => page.getByRole("list", { name: "Questions" });

/** Jump to a question by its rail label. */
async function goTo(page: Page, label: string) {
  // Optional questions carry an "opt" marker in their name.
  const row = rail(page).getByRole("button", { name: new RegExp(`^${label}( opt)?$`) });
  await row.click();
  await expect(row).toHaveAttribute("aria-current", "step");
}

/** Answer the required questions (I2–I4) so Finish reaches the summary. */
async function answerRequired(page: Page) {
  await goTo(page, "Purpose");
  await page
    .getByRole("textbox", { name: /What does it do/ })
    .fill("Track which pilot users finished onboarding.");
  await goTo(page, "Users");
  await page.getByRole("textbox", { name: "Users 1" }).fill("Coordinator: invites pilot users");
  await goTo(page, "Project type");
  await page.getByRole("radio", { name: /Web app/ }).click();
}

const INPUTS: [string, string, (p: Page) => Promise<void>][] = [
  [
    "text",
    "Name",
    async (p) =>
      expect(p.getByRole("textbox", { name: /What is the project called/ })).toBeFocused(),
  ],
  [
    "list",
    "Users",
    async (p) => {
      await p.getByRole("textbox", { name: "Users 1" }).fill("Coordinator: invites pilot users");
      await p.getByRole("textbox", { name: "Users 1" }).press("Enter");
      await expect(p.getByRole("textbox", { name: "Users 2" })).toBeFocused();
      await p.getByRole("textbox", { name: "Users 2" }).fill("Pilot user: completes the checklist");
    },
  ],
  [
    "choice",
    "Project type",
    async (p) => expect(p.getByRole("radio", { name: /Web app/ })).toBeFocused(),
  ],
  [
    "multi-text",
    "Languages",
    async (p) => {
      await p.getByRole("textbox", { name: /Which languages/ }).fill("rust");
      await p.getByRole("textbox", { name: /Which languages/ }).press("Enter");
      await p.getByRole("button", { name: "+ axum" }).click();
    },
  ],
  [
    "number",
    "Context length",
    async (p) => expect(p.getByRole("button", { name: "Increase" })).toBeVisible(),
  ],
  [
    "commands",
    "Check commands",
    async (p) => expect(p.getByRole("textbox", { name: "Build" })).toBeFocused(),
  ],
  [
    "endpoint",
    "Model",
    async (p) => expect(p.getByRole("textbox", { name: "Address" })).toBeFocused(),
  ],
];

for (const [name, size] of Object.entries(SIZES)) {
  test.describe(`${name} ${size.width}×${size.height}`, () => {
    test.use({ viewport: size });

    for (const [kind, label, act] of INPUTS) {
      test(`input: ${kind}`, async ({ page }) => {
        await openWizard(page);
        if (label !== "Name") await goTo(page, label);
        await act(page);
        await expect(page).toHaveScreenshot(`wizard-${kind}-${name}.png`);
        await expectAccessible(page);
      });
    }

    test("summary", async ({ page }) => {
      await openWizard(page);
      await answerRequired(page);
      await page.keyboard.press("ControlOrMeta+Enter");
      await expect(page.getByRole("heading", { name: "New project · Summary" })).toBeVisible();
      // Defaulted optional answers are listed as assumptions.
      await expect(page.getByText("A-INTAKE-I6")).toBeVisible();
      await expect(
        page.getByRole("checkbox", { name: /Create a git repository here/ }),
      ).toBeChecked();
      await expect(page).toHaveScreenshot(`wizard-summary-${name}.png`);
      await expectAccessible(page);
    });

    for (const outcome of ["running", "pass", "fail"] as const) {
      test(`G12 ${outcome}`, async ({ page }) => {
        await openWizard(
          page,
          outcome === "running" ? "&g12=hang" : outcome === "fail" ? "&g12=fail" : "",
        );
        await answerRequired(page);
        await page.keyboard.press("ControlOrMeta+Enter");
        await page.getByRole("button", { name: /Create project/ }).click();
        const output = page.getByRole("list", { name: "Check output" });
        if (outcome === "running") {
          await expect(output).toContainText("test tests::greets_the_project ... ok");
          await expect(page.getByText(/G12 · running scripts\/check\.sh/)).toBeVisible();
          await expect(page.getByRole("button", { name: "Stop the check" })).toBeVisible();
        } else if (outcome === "pass") {
          await expect(page.getByText("G12 · scripts/check.sh passed in 6.2 s")).toBeVisible();
          await expect(page.getByRole("button", { name: /Open project/ })).toBeVisible();
        } else {
          await expect(page.getByText("G12 · `fmt` failed")).toBeVisible();
          await expect(page.getByRole("button", { name: "Run the check again" })).toBeVisible();
        }
        await expect(page).toHaveScreenshot(`wizard-g12-${outcome}-${name}.png`);
        await expectAccessible(page);
      });
    }
  });
}

test.describe("behaviour", () => {
  test.use({ viewport: SIZES.large });

  test("Enter moves on, Tab accepts a default, Finish stops at the first missing answer", async ({
    page,
  }) => {
    await openWizard(page);
    const name = page.getByRole("textbox", { name: /What is the project called/ });
    await name.press("Tab");
    await expect(name).toHaveValue("pilot-app");
    await page.keyboard.press("Enter");
    await expect(page.getByRole("heading", { name: "New project · 2 of 16" })).toBeVisible();
    await page.keyboard.press("ControlOrMeta+Enter");
    await expect(page.getByRole("heading", { name: "New project · 2 of 16" })).toBeVisible();
    await expect(
      page.getByRole("status").filter({ hasText: "Answer Purpose first." }),
    ).toBeVisible();
  });

  test("Create sends the answers and opens the project at the end", async ({ page }) => {
    await openWizard(page);
    await answerRequired(page);
    await goTo(page, "Sprint length");
    await page.getByRole("button", { name: "Increase" }).click();
    await page.keyboard.press("ControlOrMeta+Enter");
    await page.getByRole("checkbox", { name: /Create a git repository here/ }).uncheck();
    await page.getByRole("button", { name: /Create project/ }).click();
    await page.getByRole("button", { name: /Open project/ }).click();
    const calls = await page.evaluate(() => window.__qbootMock?.calls ?? []);
    const init = calls.find((c) => c.cmd === "init_project")?.args as {
      path: string;
      gitInit: boolean;
      answers: { sprintTasks: number | null; projectType: string };
    };
    expect(init.path).toBe("~/work/pilot-app");
    expect(init.gitInit).toBe(false);
    expect(init.answers.sprintTasks).toBe(9);
    expect(init.answers.projectType).toBe("web-app");
    expect(calls.map((c) => c.cmd)).toContain("open_project_path");
  });

  test("a folder that is not a project offers init; one that is offers to open", async ({
    page,
  }) => {
    await page.goto("/?window=welcome");
    await expect(page.getByText("Open demo project")).toBeVisible();
    await page.evaluate(() => window.__qbootMock?.emit("offer_init", "~/work/new-thing"));
    const offer = page.getByRole("dialog", { name: "Not a qboot project" });
    await expect(offer).toContainText("~/work/new-thing has no qboot.toml");
    await offer.getByRole("button", { name: /Create a project here/ }).click();
    await expect(page.getByRole("region", { name: "New project" })).toBeVisible();
    await page.getByRole("button", { name: "Cancel" }).click();
    await page.evaluate(() => window.__qbootMock?.emit("offer_open", "~/work/doc-approvals"));
    await expect(page.getByRole("dialog", { name: "Already a qboot project" })).toBeVisible();
  });
});
