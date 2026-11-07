import { expect, test } from "@playwright/test";

import { SIZES, expectAccessible, expectNoOverflow, openDemo, openWelcome } from "./helpers";

for (const [name, viewport] of Object.entries(SIZES)) {
  test.describe(`${name} theme switcher`, () => {
    test.use({ viewport });

    test("saves every theme, follows system appearance and survives reopening", async ({
      page,
    }) => {
      await openDemo(page);
      const theme = page.getByRole("combobox", { name: "Theme", exact: true });
      await theme.focus();
      await expect(theme).toBeFocused();
      for (const setting of ["tensorbee-light", "high-contrast", "tensorbee-dark"]) {
        await theme.selectOption(setting);
        await expect(theme).toBeEnabled();
        await expect(page.locator("html")).toHaveAttribute("data-theme", setting);
        // WebKit may resolve inherited styles on the following rendering frame.
        // Check actual rendered colours before measuring their contrast.
        const text =
          setting === "tensorbee-light"
            ? "rgb(10, 10, 10)"
            : setting === "high-contrast"
              ? "rgb(255, 255, 255)"
              : "rgb(250, 250, 250)";
        const background =
          setting === "tensorbee-light"
            ? "rgb(255, 255, 255)"
            : setting === "high-contrast"
              ? "rgb(0, 0, 0)"
              : "rgb(10, 10, 10)";
        await expect(page.locator("h1")).toHaveCSS("color", text);
        await expect(page.locator("main")).toHaveCSS("background-color", background);
        await expectNoOverflow(page);
        await expect(page).toHaveScreenshot(`theme-${setting}-${name}.png`);
        await expectAccessible(page);
      }
      await theme.selectOption("system");
      await expect(theme).toBeEnabled();
      await page.emulateMedia({ colorScheme: "light" });
      await expect(page.locator("html")).toHaveAttribute("data-theme", "tensorbee-light");
      await page.emulateMedia({ colorScheme: "dark" });
      await expect(page.locator("html")).toHaveAttribute("data-theme", "tensorbee-dark");
      await page.reload();
      await expect(theme).toHaveValue("system");
      await theme.selectOption("tensorbee-light");
      await expect(theme).toBeEnabled();
      await page.reload();
      await expect(theme).toHaveValue("tensorbee-light");
      await expect(page.locator("html")).toHaveAttribute("data-theme", "tensorbee-light");
      await expect(page).toHaveScreenshot(`theme-light-${name}.png`);
    });

    test("welcome offers the same saved preference", async ({ page }) => {
      await openWelcome(page);
      const theme = page.getByRole("combobox", { name: "Theme", exact: true });
      await theme.selectOption("high-contrast");
      await expect(theme).toBeEnabled();
      await expect(page.locator("html")).toHaveAttribute("data-theme", "high-contrast");
      await page.reload();
      await expect(theme).toHaveValue("high-contrast");
      await expectAccessible(page);
      await expectNoOverflow(page);
    });
  });
}
