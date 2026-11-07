# Instructions

- Following Playwright test failed.
- Explain why, be concise, respect Playwright best practices.
- Provide a snippet of code with the fix, if possible.

# Test info

- Name: sources.spec.ts >> Sources small >> disables mutation for retained observations and absent workers
- Location: e2e/sources.spec.ts:152:5

# Error details

```
Error: expect(page).toHaveScreenshot(expected) failed

  1316 pixels (ratio 0.01 of all image pixels) are different.

  Snapshot: source-readonly-small.png

Call log:
  - Expect "toHaveScreenshot(source-readonly-small.png)" with timeout 5000ms
    - verifying given screenshot expectation
  - taking page screenshot
    - disabled all CSS animations
  - waiting for fonts to load...
  - fonts loaded
  - 1316 pixels (ratio 0.01 of all image pixels) are different.
  - waiting 100ms before taking screenshot
  - taking page screenshot
    - disabled all CSS animations
  - waiting for fonts to load...
  - fonts loaded
  - captured a stable screenshot
  - 1316 pixels (ratio 0.01 of all image pixels) are different.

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
        - status [ref=e106]: "Open in another qboot window. This window is read-only: it shows changes but cannot save."
        - generic [ref=e109]:
          - heading "Source document" [level=1] [ref=e110]
          - list "Details" [ref=e111]:
            - listitem [ref=e112]: 2026-10-27T09:30:00Z
        - generic [ref=e113]:
          - button "Sources" [ref=e114]
          - button "Refresh sources" [disabled] [ref=e117]
          - button "Reload observation" [ref=e123]
          - button "Open in editor" [ref=e124]
          - button "Reveal" [ref=e130]
        - status [ref=e135]: Read-only retained observation. Current disk presence is unverified; extraction is disabled.
        - region "Source evidence" [active] [ref=e136]:
          - article [ref=e137]:
            - heading "docs/reference/reference.pdf" [level=2] [ref=e138]
            - paragraph [ref=e139]:
              - generic [ref=e140]: Observed version
            - paragraph [ref=e141]: Retained text is source material. It has not been approved as application requirements.
            - generic [ref=e142]:
              - text: Retained version
              - combobox "Retained version" [ref=e143]:
                - option "2026-10-27T09:30:00Z · 0d7df1ba8593 · extracted" [selected]
                - option "2026-10-27T09:30:00Z · 24ea9bd2a358"
            - generic [ref=e144]:
              - term [ref=e145]: Original SHA256
              - definition [ref=e146]: 21e13f272aa411e23c6f657028c2db3430c348984ebfa28c8e153256da4f7fec
              - term [ref=e147]: Receipt
              - definition [ref=e148]: 0d7df1ba8593c64cf30871d5d9201271477fe1a0bde94ef4ac245345fb72d3f6
            - paragraph [ref=e149]:
              - generic [ref=e150]: Text retained
            - paragraph [ref=e151]: qboot-local-pdf qboot-extractor-v1/lopdf-0.47.0/zip-9.3.0/quick-xml-0.42.0 · 2 pages · 0 incomplete pages
            - region "Page 1 · segment 1" [ref=e152]:
              - heading "Page 1 · segment 1" [level=3] [ref=e153]
              - generic [ref=e154]: Onboarding checklist Café users have five steps. Each step begins Pending. Extraction fixture - page 1
            - region "Page 2 · segment 1" [ref=e155]:
              - heading "Page 2 · segment 1" [level=3] [ref=e156]
              - generic [ref=e157]: "Reset behaviour Reset restores all five steps to Pending. Review code: Ω-42. Extraction fixture - page 2"
      - generic [ref=e158]:
        - generic [aria-hidden] [ref=e159]: ❯
        - textbox "Composer" [ref=e160]:
          - /placeholder: Type / for actions
  - contentinfo "Status" [ref=e161]:
    - generic [ref=e162]: vision · not started
    - generic [ref=e164]:
      - generic [ref=e165]:
        - generic [ref=e166]: "?"
        - text: help
      - generic [ref=e167]:
        - generic [ref=e168]: ⌘K
        - text: commands
      - generic [ref=e169]:
        - generic [ref=e170]: F6
        - text: focus
      - generic [ref=e171]:
        - generic [ref=e172]: ↑↓
        - text: scroll
```

# Test source

```ts
  60  |           path: pdf,
  61  |           receipt: required(before.rows.find((r) => r.path === pdf)).receipt,
  62  |           inventoryHead: before.inventoryHead,
  63  |         },
  64  |       });
  65  |       expect(calls.filter((c) => c.cmd === "project_run" || c.cmd === "project_view")).toEqual([]);
  66  |       await expect(page).toHaveScreenshot(`source-pdf-${name}.png`);
  67  |       await expectAccessible(page);
  68  |       await expectNoOverflow(page);
  69  |     });
  70  | 
  71  |     test("retains prior text and provenance after correction and removal", async ({ page }) => {
  72  |       await openSources(page, "&sourceState=corrected");
  73  |       await openSource(page, notes);
  74  |       const current = required(
  75  |         Object.values(required(sourceDetails.corrected)).find(
  76  |           (v) => v.selection.path === notes && v.selectedIsObserved,
  77  |         ),
  78  |       );
  79  |       await page
  80  |         .getByRole("combobox", { name: "Retained version" })
  81  |         .selectOption(required(current.history[1]).receipt);
  82  |       await expect(page.getByText("Historical retained version", { exact: true })).toBeVisible();
  83  |       await expect(
  84  |         page.getByText("<script>window.sourceExecuted = true</script>", { exact: true }),
  85  |       ).toBeVisible();
  86  |       expect(
  87  |         await page.evaluate(() => (window as unknown as Record<string, unknown>).sourceExecuted),
  88  |       ).toBeUndefined();
  89  |       const old = await receipt(page).innerText();
  90  |       await changeSources(page, "removed");
  91  |       await expect(page.getByText(/Not present in the last observation/)).toBeVisible();
  92  |       await expect(receipt(page)).toHaveText(old);
  93  |       await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
  94  |       await expect(page).toHaveScreenshot(`source-removed-history-${name}.png`);
  95  |       await expectAccessible(page);
  96  |       await expectNoOverflow(page);
  97  |     });
  98  | 
  99  |     test("shows partial coverage and flags a completed scan extraction", async ({ page }) => {
  100 |       await openSources(page, "&sourceState=partial");
  101 |       await expect(page.getByRole("table", { name: "Document sources" })).toContainText(
  102 |         "Partial text",
  103 |       );
  104 |       await openSource(page, "docs/reference/partial.pdf");
  105 |       await expect(page.getByText(/incomplete pages?/)).toBeVisible();
  106 |       await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
  107 |       await expect(page).toHaveScreenshot(`source-partial-${name}.png`);
  108 |       await goBack(page);
  109 |       await openSource(page, "docs/reference/scan.pdf");
  110 |       await page.getByRole("button", { name: "Extract text", exact: true }).click();
  111 |       await expect(page.getByText("Text extraction needed", { exact: true })).toBeVisible();
  112 |       await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
  113 |       await expect(page).toHaveScreenshot(`source-scan-${name}.png`);
  114 |       await expectAccessible(page);
  115 |     });
  116 | 
  117 |     test("cancels without replacing the retained source", async ({ page }) => {
  118 |       await openSources(page, "&extract=hang");
  119 |       await openSource(page, pdf);
  120 |       const before = await receipt(page).innerText();
  121 |       await page.getByRole("button", { name: "Extract text", exact: true }).click();
  122 |       await page.getByRole("button", { name: "Cancel extraction", exact: true }).click();
  123 |       await expect(page.getByRole("alert")).toContainText("cancelled");
  124 |       await expect(receipt(page)).toHaveText(before);
  125 |       await expect(page.getByRole("button", { name: "Extract text", exact: true })).toBeEnabled();
  126 |       await expect(
  127 |         page.getByRole("button", { name: "Cancel extraction", exact: true }),
  128 |       ).toHaveCount(0);
  129 |       await expect(page).toHaveScreenshot(`source-cancel-${name}.png`);
  130 |       await expectAccessible(page);
  131 |     });
  132 | 
  133 |     test("shows DOCX paragraph and transcript timestamp provenance", async ({ page }) => {
  134 |       await openSources(page, "&sourceState=docx");
  135 |       await openSource(page, "docs/reference/word.docx");
  136 |       await expect(
  137 |         page.getByRole("heading", { name: /word\/document.xml.*paragraph/ }).first(),
  138 |       ).toBeVisible();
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
> 160 |       await expect(page).toHaveScreenshot(`source-readonly-${name}.png`);
      |                          ^ Error: expect(page).toHaveScreenshot(expected) failed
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
  239 |       await expect(page).toHaveScreenshot(`source-managed-history-${name}.png`);
  240 |       await expectAccessible(page);
  241 |     });
  242 |   });
  243 | }
  244 | 
```