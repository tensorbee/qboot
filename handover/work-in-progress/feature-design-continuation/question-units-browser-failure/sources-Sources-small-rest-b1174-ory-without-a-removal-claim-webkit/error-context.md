# Instructions

- Following Playwright test failed.
- Explain why, be concise, respect Playwright best practices.
- Provide a snippet of code with the fix, if possible.

# Test info

- Name: sources.spec.ts >> Sources small >> restored registered files show retained history without a removal claim
- Location: e2e/sources.spec.ts:223:5

# Error details

```
Error: expect(page).toHaveScreenshot(expected) failed

  1252 pixels (ratio 0.01 of all image pixels) are different.

  Snapshot: source-managed-history-small.png

Call log:
  - Expect "toHaveScreenshot(source-managed-history-small.png)" with timeout 5000ms
    - verifying given screenshot expectation
  - taking page screenshot
    - disabled all CSS animations
  - waiting for fonts to load...
  - fonts loaded
  - 1252 pixels (ratio 0.01 of all image pixels) are different.
  - waiting 100ms before taking screenshot
  - taking page screenshot
    - disabled all CSS animations
  - waiting for fonts to load...
  - fonts loaded
  - captured a stable screenshot
  - 1252 pixels (ratio 0.01 of all image pixels) are different.

```

# Page snapshot

```yaml
- generic [ref=e3]:
  - banner [ref=e4]:
    - generic [ref=e5]:
      - img "qboot by TensorBee" [ref=e6]
      - generic [ref=e27]: source-intake
    - list "Layers" [ref=e29]:
      - listitem [ref=e30]:
        - button "Vision · not started" [ref=e31]:
          - generic [aria-hidden] [ref=e32]: "1"
      - listitem [ref=e36]:
        - button "Architecture · not started" [ref=e37]:
          - generic [aria-hidden] [ref=e38]: "2"
      - listitem [ref=e42]:
        - button "Contracts · not started" [ref=e43]:
          - generic [aria-hidden] [ref=e44]: "3"
      - listitem [ref=e48]:
        - button "Backlog · not started" [ref=e49]:
          - generic [aria-hidden] [ref=e50]: "4"
      - listitem [ref=e54]:
        - button "Sprint 0 · not ready" [ref=e55]:
          - generic [aria-hidden] [ref=e56]: "5"
    - generic [ref=e60]:
      - generic [ref=e61]:
        - generic [ref=e62]: Theme
        - combobox "Theme" [ref=e63]:
          - option "Dark" [selected]
          - option "Light"
          - option "High contrast"
          - option "System"
      - 'button "Model offline: qwen3.8:27b 32K 12 T/S. Open Doctor" [ref=e64]':
        - generic [ref=e67]: qwen3.8:27b 32K 12 T/S
      - button "Command palette ⌘K" [ref=e68]:
        - generic [ref=e69]: Command palette
        - generic [ref=e70]: ⌘K
  - generic [ref=e71]:
    - navigation "Sidebar" [ref=e73]:
      - listbox "Project" [ref=e74]:
        - option "Home" [ref=e75]
        - option "Vision" [ref=e79]:
          - img "not started" [ref=e80]
        - option "Architecture" [ref=e82]:
          - img "not started" [ref=e83]
        - option "Contracts" [ref=e85]:
          - img "not started" [ref=e86]
        - option "Backlog" [ref=e88]:
          - img "not started" [ref=e89]
        - option "Sprint 0" [ref=e91]:
          - img "not started" [ref=e92]
        - option "Calls" [ref=e94]
        - option "Sources" [selected] [ref=e99]
    - generic [ref=e104]:
      - main "Sources" [ref=e105]:
        - generic [ref=e106]:
          - heading "Source document" [level=1] [ref=e107]
          - list "Details" [ref=e108]:
            - listitem [ref=e109]: 2026-10-27T09:30:00Z
        - generic [ref=e110]:
          - button "Sources" [ref=e111]
          - button "Refresh sources" [ref=e114]
          - button "Open in editor" [ref=e120]
          - button "Reveal" [ref=e126]
        - region "Source evidence" [active] [ref=e131]:
          - article [ref=e132]:
            - heading "docs/intake.md" [level=2] [ref=e133]
            - paragraph [ref=e134]:
              - generic [ref=e135]: Historical retained version
            - paragraph [ref=e136]: This path matched its registered version in the last observation. Showing earlier retained input.
            - paragraph [ref=e137]: Retained text is source material. It has not been approved as application requirements.
            - generic [ref=e138]:
              - text: Retained version
              - combobox "Retained version" [ref=e139]:
                - option "2026-10-27T09:30:00Z · f4293eb9103f" [selected]
            - generic [ref=e140]:
              - term [ref=e141]: Original SHA256
              - definition [ref=e142]: 42d41f6623721f82a5b0255df6a700622d53a482e98f4c790fc0dd09038acebf
              - term [ref=e143]: Receipt
              - definition [ref=e144]: f4293eb9103f4502c5c500486556b0ef27285fd5f73a0b3be3ea13aa202bb5dd
            - paragraph [ref=e145]:
              - generic [ref=e146]: Text retained
            - paragraph [ref=e147]: qboot-utf8-lines-v1 · 1 retained text unit
            - region "Lines 1–1" [ref=e148]:
              - heading "Lines 1–1" [level=3] [ref=e149]
              - generic [ref=e150]: Outside edit of registered intake.
      - generic [ref=e151]:
        - generic [aria-hidden] [ref=e152]: ❯
        - textbox "Composer" [ref=e153]:
          - /placeholder: Type / for actions
  - contentinfo "Status" [ref=e154]:
    - generic [ref=e155]: vision · not started
    - generic [ref=e157]:
      - generic [ref=e158]:
        - generic [ref=e159]: "?"
        - text: help
      - generic [ref=e160]:
        - generic [ref=e161]: ⌘K
        - text: commands
      - generic [ref=e162]:
        - generic [ref=e163]: F6
        - text: focus
      - generic [ref=e164]:
        - generic [ref=e165]: ↑↓
        - text: scroll
```

# Test source

```ts
  139 |       await expect(page.getByText(/document parts?.*incomplete parts?/)).toBeVisible();
  140 |       await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
  141 |       await expect(page).toHaveScreenshot(`source-docx-${name}.png`);
  142 |       await goBack(page);
  143 |       await openSource(page, "docs/reference/call.vtt");
  144 |       await expect(page.getByRole("heading", { name: /1000–2500 ms.*line/ })).toBeVisible();
  145 |       await expect(
  146 |         page.getByText("Keep the original transcript timing.", { exact: true }),
  147 |       ).toBeVisible();
  148 |       await expect(page).toHaveScreenshot(`source-transcript-${name}.png`);
  149 |       await expectAccessible(page);
  150 |     });
  151 | 
  152 |     test("disables mutation for retained observations and absent workers", async ({ page }) => {
  153 |       await openSources(page, "&sourceState=retained");
  154 |       await openSource(page, pdf);
  155 |       await expect(page.getByText(/Current disk presence is unverified/)).toBeVisible();
  156 |       await expect(
  157 |         page.getByRole("button", { name: "Refresh sources", exact: true }),
  158 |       ).toBeDisabled();
  159 |       await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
  160 |       await expect(page).toHaveScreenshot(`source-readonly-${name}.png`);
  161 |       await expectAccessible(page);
  162 |       await openSources(page, "&worker=missing");
  163 |       await openSource(page, pdf);
  164 |       await expect(page.getByText(/Local text extraction is unavailable/)).toBeVisible();
  165 |       await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
  166 |       await expect(page).toHaveScreenshot(`source-worker-missing-${name}.png`);
  167 |       await expectAccessible(page);
  168 |     });
  169 | 
  170 |     test("failed and stale jobs cannot attach text to an old selection", async ({ page }) => {
  171 |       await openSources(page, "&extract=fail");
  172 |       await openSource(page, pdf);
  173 |       const before = await receipt(page).innerText();
  174 |       await page.getByRole("button", { name: "Extract text", exact: true }).click();
  175 |       await expect(page.getByRole("alert")).toContainText("extractor failed");
  176 |       await expect(receipt(page)).toHaveText(before);
  177 |       await openSources(page, "&extract=slow");
  178 |       await openSource(page, pdf);
  179 |       const selected = await receipt(page).innerText();
  180 |       await page.getByRole("button", { name: "Extract text", exact: true }).click();
  181 |       await expect(
  182 |         page.getByRole("button", { name: "Cancel extraction", exact: true }),
  183 |       ).toBeVisible();
  184 |       await changeSources(page, "corrected");
  185 |       await expect(page.getByRole("alert")).toContainText("history changed during extraction");
  186 |       await expect(receipt(page)).toHaveText(selected);
  187 |       await expect(page.getByText(/No text extraction is attached/)).toBeVisible();
  188 |       await expectAccessible(page);
  189 |     });
  190 | 
  191 |     test("legacy binary viewing uses metadata without activating Sources", async ({ page }) => {
  192 |       await openDemo(page);
  193 |       await expect(page.getByRole("option", { name: "Sources", exact: true })).toHaveCount(0);
  194 |       await openFile(page, "docs/reference.pdf");
  195 |       await expect(page.getByRole("heading", { name: "Binary document" })).toBeVisible();
  196 |       await expect(page.getByText("30 bytes", { exact: true })).toBeVisible();
  197 |       await expect(page.getByText(/private binary stream/)).toHaveCount(0);
  198 |       await page.getByRole("button", { name: "Reveal", exact: true }).click();
  199 |       expect(
  200 |         await page.evaluate(
  201 |           () => window.__qbootMock?.calls.filter((c) => c.cmd === "project_reveal").at(-1)?.args,
  202 |         ),
  203 |       ).toEqual({ path: "docs/reference.pdf" });
  204 |       await expect(page).toHaveScreenshot(`binary-metadata-${name}.png`);
  205 |       await expectAccessible(page);
  206 |     });
  207 | 
  208 |     test("untracked binary paths keep original-file actions in activated projects", async ({
  209 |       page,
  210 |     }) => {
  211 |       await openSources(page);
  212 |       await openFile(page, "backlog/screens/design.png");
  213 |       await expect(page.getByRole("heading", { name: "Binary document" })).toBeVisible();
  214 |       await expect(page.getByRole("button", { name: "Reveal", exact: true })).toBeVisible();
  215 |       const calls = await page.evaluate(() => window.__qbootMock?.calls ?? []);
  216 |       expect(calls.filter((call) => call.cmd === "project_source_path")).toHaveLength(0);
  217 |       expect(calls.filter((call) => call.cmd === "project_view").at(-1)?.args).toEqual({
  218 |         path: "backlog/screens/design.png",
  219 |       });
  220 |       await expectAccessible(page);
  221 |     });
  222 | 
  223 |     test("restored registered files show retained history without a removal claim", async ({
  224 |       page,
  225 |     }) => {
  226 |       await openSources(page, "&sourceState=managed-restored");
  227 |       await expect(page.getByRole("table", { name: "Document sources" })).toContainText(
  228 |         "Registered artefact · retained history",
  229 |       );
  230 |       await openSource(page, "docs/intake.md");
  231 |       await expect(
  232 |         page.getByText(/This path matched its registered version in the last observation/),
  233 |       ).toBeVisible();
  234 |       await expect(page.getByText(/Not present in the last observation/)).toHaveCount(0);
  235 |       await expect(
  236 |         page.getByText("Outside edit of registered intake.", { exact: true }),
  237 |       ).toBeVisible();
  238 |       await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
> 239 |       await expect(page).toHaveScreenshot(`source-managed-history-${name}.png`);
      |                          ^ Error: expect(page).toHaveScreenshot(expected) failed
  240 |       await expectAccessible(page);
  241 |     });
  242 |   });
  243 | }
  244 | 
```