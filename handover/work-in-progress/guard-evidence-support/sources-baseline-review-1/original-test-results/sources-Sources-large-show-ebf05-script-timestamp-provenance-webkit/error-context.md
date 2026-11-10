# Instructions

- Following Playwright test failed.
- Explain why, be concise, respect Playwright best practices.
- Provide a snippet of code with the fix, if possible.

# Test info

- Name: sources.spec.ts >> Sources large >> shows DOCX paragraph and transcript timestamp provenance
- Location: e2e/sources.spec.ts:133:5

# Error details

```
Error: expect(page).toHaveScreenshot(expected) failed

  1364 pixels (ratio 0.01 of all image pixels) are different.

  Snapshot: source-docx-large.png

Call log:
  - Expect "toHaveScreenshot(source-docx-large.png)" with timeout 5000ms
    - verifying given screenshot expectation
  - taking page screenshot
    - disabled all CSS animations
  - waiting for fonts to load...
  - fonts loaded
  - 1364 pixels (ratio 0.01 of all image pixels) are different.
  - waiting 100ms before taking screenshot
  - taking page screenshot
    - disabled all CSS animations
  - waiting for fonts to load...
  - fonts loaded
  - captured a stable screenshot
  - 1364 pixels (ratio 0.01 of all image pixels) are different.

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
          - generic [ref=e33]: Vision
          - generic [ref=e36]: · not started
      - listitem [ref=e37]:
        - button "Architecture · not started" [ref=e38]:
          - generic [aria-hidden] [ref=e39]: "2"
          - generic [ref=e40]: Architecture
          - generic [ref=e43]: · not started
      - listitem [ref=e44]:
        - button "Contracts · not started" [ref=e45]:
          - generic [aria-hidden] [ref=e46]: "3"
          - generic [ref=e47]: Contracts
          - generic [ref=e50]: · not started
      - listitem [ref=e51]:
        - button "Backlog · not started" [ref=e52]:
          - generic [aria-hidden] [ref=e53]: "4"
          - generic [ref=e54]: Backlog
          - generic [ref=e57]: · not started
      - listitem [ref=e58]:
        - button "Sprint 0 · not ready" [ref=e59]:
          - generic [aria-hidden] [ref=e60]: "5"
          - generic [ref=e61]: Sprint 0
          - generic [ref=e64]: · not ready
    - generic [ref=e65]:
      - generic [ref=e66]:
        - generic [ref=e67]: Theme
        - combobox "Theme" [ref=e68]:
          - option "Dark" [selected]
          - option "Light"
          - option "High contrast"
          - option "System"
      - 'button "Model offline: qwen3.8:27b 32K 12 T/S. Open Doctor" [ref=e69]':
        - generic [ref=e72]: qwen3.8:27b 32K 12 T/S
      - button "Command palette ⌘K" [ref=e73]:
        - generic [ref=e74]: Command palette
        - generic [ref=e75]: ⌘K
  - generic [ref=e76]:
    - generic [ref=e77]:
      - navigation "Sidebar" [ref=e78]:
        - listbox "Project" [ref=e79]:
          - option "Home" [ref=e80]
          - generic [ref=e85]: Layers
          - option "not started Vision" [ref=e86]:
            - img "not started" [ref=e87]
            - generic [ref=e89]: Vision
          - option "not started Architecture" [ref=e90]:
            - img "not started" [ref=e91]
            - generic [ref=e93]: Architecture
          - option "not started Contracts" [ref=e94]:
            - img "not started" [ref=e95]
            - generic [ref=e97]: Contracts
          - option "not started Backlog" [ref=e98]:
            - img "not started" [ref=e99]
            - generic [ref=e101]: Backlog
          - option "not started Sprint 0" [ref=e102]:
            - img "not started" [ref=e103]
            - generic [ref=e105]: Sprint 0
          - option "Calls" [ref=e106]
          - option "Sources" [selected] [ref=e112]
        - generic [ref=e118]:
          - generic [ref=e119]: Files
          - tree "Files" [ref=e120]:
            - treeitem "backlog" [expanded] [level=1] [ref=e121]
            - treeitem "screens" [expanded] [level=2] [ref=e125]
            - treeitem "design.png" [level=3] [ref=e129]
            - treeitem "docs" [expanded] [level=1] [ref=e134]
            - treeitem "diagrams" [level=2] [ref=e138]
            - treeitem "reference" [expanded] [level=2] [ref=e142]
            - treeitem "call.vtt" [level=3] [ref=e146]
            - treeitem "call.wav" [level=3] [ref=e151]
            - treeitem "invalid.txt" [level=3] [ref=e156]
            - treeitem "notes.md" [level=3] [ref=e161]
            - treeitem "partial.pdf" [level=3] [ref=e166]
            - treeitem "reference.pdf" [level=3] [ref=e171]
            - treeitem "scan.pdf" [level=3] [ref=e176]
            - treeitem "word.docx" [level=3] [ref=e181]
            - treeitem "assumptions.md, generated" [level=2] [ref=e186]:
              - generic [ref=e190]: assumptions.md
            - treeitem "assumptions.toml" [level=2] [ref=e191]
            - treeitem "intake.md, generated" [level=2] [ref=e196]:
              - generic [ref=e200]: intake.md
            - treeitem "questions.md, generated" [level=2] [ref=e201]:
              - generic [ref=e205]: questions.md
            - treeitem "questions.toml" [level=2] [ref=e206]
            - treeitem "requirements.md, generated" [level=2] [ref=e211]:
              - generic [ref=e215]: requirements.md
            - treeitem "requirements.toml" [level=2] [ref=e216]
            - treeitem "scripts" [expanded] [level=1] [ref=e221]
            - treeitem "check.sh" [level=2] [ref=e225]
            - treeitem "CONVENTIONS.md" [level=1] [ref=e230]
            - treeitem "lessons.md" [level=1] [ref=e235]
            - treeitem "qboot.toml" [level=1] [ref=e240]
      - separator "Resize sidebar"
    - generic [ref=e245]:
      - main "Sources" [ref=e246]:
        - generic [ref=e247]:
          - heading "Source document" [level=1] [ref=e248]
          - list "Details" [ref=e249]:
            - listitem [ref=e250]: 2026-10-27T09:30:00Z
        - generic [ref=e251]:
          - button "Sources" [ref=e252]
          - button "Refresh sources" [ref=e255]
          - button "Open in editor" [ref=e261]
          - button "Reveal" [ref=e267]
        - region "Source evidence" [active] [ref=e272]:
          - article [ref=e273]:
            - heading "docs/reference/word.docx" [level=2] [ref=e274]
            - paragraph [ref=e275]:
              - generic [ref=e276]: Observed version
            - paragraph [ref=e277]: Retained text is source material. It has not been approved as application requirements.
            - generic [ref=e278]:
              - text: Retained version
              - combobox "Retained version" [ref=e279]:
                - option "2026-10-27T09:30:00Z · 2ae4f4e0ea02 · extracted" [selected]
                - option "2026-10-27T09:30:00Z · ede0f9f9961d"
            - generic [ref=e280]:
              - term [ref=e281]: Original SHA256
              - definition [ref=e282]: ec5d6a16c466d670b325c1cf2a39c19b9dc2ed98b433f4ab513fa7aa666c99c3
              - term [ref=e283]: Receipt
              - definition [ref=e284]: 2ae4f4e0ea027ea52e3ab0fbf8a641169d1872e538bf884e5ddbf9e76a40eef7
            - paragraph [ref=e285]:
              - generic [ref=e286]: Text retained
            - paragraph [ref=e287]: qboot-local-docx qboot-extractor-v1/lopdf-0.47.0/zip-9.3.0/quick-xml-0.42.0 · 3 document parts · 0 incomplete parts
            - region "word/document.xml · paragraph 2" [ref=e288]:
              - heading "word/document.xml · paragraph 2" [level=3] [ref=e289]
              - generic [ref=e290]: Café & five steps.
            - region "word/footnotes.xml · paragraph 2" [ref=e291]:
              - heading "word/footnotes.xml · paragraph 2" [level=3] [ref=e292]
              - generic [ref=e293]: Footnote requirement.
            - region "word/header1.xml · paragraph 1" [ref=e294]:
              - heading "word/header1.xml · paragraph 1" [level=3] [ref=e295]
              - generic [ref=e296]: Header context.
      - generic [ref=e297]:
        - generic [aria-hidden] [ref=e298]: ❯
        - textbox "Composer" [ref=e299]:
          - /placeholder: Type / for actions
    - generic [ref=e300]:
      - separator "Resize inspector"
      - complementary "Inspector" [ref=e301]:
        - heading "Sources" [level=2] [ref=e303]
        - region "Inspector content" [ref=e304]
  - contentinfo "Status" [ref=e305]:
    - generic [ref=e306]: vision · not started
    - generic [ref=e308]:
      - generic [ref=e309]:
        - generic [ref=e310]: "?"
        - text: help
      - generic [ref=e311]:
        - generic [ref=e312]: ⌘K
        - text: commands
      - generic [ref=e313]:
        - generic [ref=e314]: F6
        - text: focus
      - generic [ref=e315]:
        - generic [ref=e316]: ↑↓
        - text: scroll
```

# Test source

```ts
  41  |     test("extracts a selected PDF locally with the model offline", async ({ page }) => {
  42  |       await openSources(page);
  43  |       await expect(page.getByRole("table", { name: "Document sources" })).toContainText(
  44  |         "Invalid text",
  45  |       );
  46  |       await expect(page).toHaveScreenshot(`source-list-${name}.png`);
  47  |       await expectAccessible(page);
  48  |       await expectNoOverflow(page);
  49  |       await openSource(page, pdf);
  50  |       const original = await page.locator(".sources-metadata dd").first().innerText();
  51  |       await page.getByRole("button", { name: "Extract text", exact: true }).click();
  52  |       await expect(page.getByRole("heading", { name: /Page 1.*segment/ })).toBeVisible();
  53  |       await expect(page.getByText(/Café/).first()).toBeVisible();
  54  |       await expect(page.getByRole("button", { name: "Extract text", exact: true })).toHaveCount(0);
  55  |       await expect(page.locator(".sources-metadata dd").first()).toHaveText(original);
  56  |       const calls = await page.evaluate(() => window.__qbootMock?.calls ?? []);
  57  |       const before = required(sourceStates.before).sources;
  58  |       expect(calls.find((c) => c.cmd === "project_extract_source")?.args).toEqual({
  59  |         selection: {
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
> 141 |       await expect(page).toHaveScreenshot(`source-docx-${name}.png`);
      |                          ^ Error: expect(page).toHaveScreenshot(expected) failed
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
  239 |       await expect(page).toHaveScreenshot(`source-managed-history-${name}.png`);
  240 |       await expectAccessible(page);
  241 |     });
```