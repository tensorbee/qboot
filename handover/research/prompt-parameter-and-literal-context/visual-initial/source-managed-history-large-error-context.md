# Instructions

- Following Playwright test failed.
- Explain why, be concise, respect Playwright best practices.
- Provide a snippet of code with the fix, if possible.

# Test info

- Name: sources.spec.ts >> Sources large >> restored registered files show retained history without a removal claim
- Location: e2e/sources.spec.ts:223:5

# Error details

```
Error: expect(page).toHaveScreenshot(expected) failed

  1315 pixels (ratio 0.01 of all image pixels) are different.

  Snapshot: source-managed-history-large.png

Call log:
  - Expect "toHaveScreenshot(source-managed-history-large.png)" with timeout 5000ms
    - verifying given screenshot expectation
  - taking page screenshot
    - disabled all CSS animations
  - waiting for fonts to load...
  - fonts loaded
  - 1315 pixels (ratio 0.01 of all image pixels) are different.
  - waiting 100ms before taking screenshot
  - taking page screenshot
    - disabled all CSS animations
  - waiting for fonts to load...
  - fonts loaded
  - captured a stable screenshot
  - 1315 pixels (ratio 0.01 of all image pixels) are different.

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
            - treeitem "partial.pdf" [level=3] [ref=e161]
            - treeitem "reference.pdf" [level=3] [ref=e166]
            - treeitem "scan.pdf" [level=3] [ref=e171]
            - treeitem "word.docx" [level=3] [ref=e176]
            - treeitem "assumptions.md, generated" [level=2] [ref=e181]:
              - generic [ref=e185]: assumptions.md
            - treeitem "assumptions.toml" [level=2] [ref=e186]
            - treeitem "intake.md, generated" [level=2] [ref=e191]:
              - generic [ref=e195]: intake.md
            - treeitem "questions.md, generated" [level=2] [ref=e196]:
              - generic [ref=e200]: questions.md
            - treeitem "questions.toml" [level=2] [ref=e201]
            - treeitem "requirements.md, generated" [level=2] [ref=e206]:
              - generic [ref=e210]: requirements.md
            - treeitem "requirements.toml" [level=2] [ref=e211]
            - treeitem "scripts" [expanded] [level=1] [ref=e216]
            - treeitem "check.sh" [level=2] [ref=e220]
            - treeitem "CONVENTIONS.md" [level=1] [ref=e225]
            - treeitem "lessons.md" [level=1] [ref=e230]
            - treeitem "qboot.toml" [level=1] [ref=e235]
      - separator "Resize sidebar"
    - generic [ref=e240]:
      - main "Sources" [ref=e241]:
        - generic [ref=e242]:
          - heading "Source document" [level=1] [ref=e243]
          - list "Details" [ref=e244]:
            - listitem [ref=e245]: 2026-10-27T09:30:00Z
        - generic [ref=e246]:
          - button "Sources" [ref=e247]
          - button "Refresh sources" [ref=e250]
          - button "Open in editor" [ref=e256]
          - button "Reveal" [ref=e262]
        - region "Source evidence" [active] [ref=e267]:
          - article [ref=e268]:
            - heading "docs/intake.md" [level=2] [ref=e269]
            - paragraph [ref=e270]:
              - generic [ref=e271]: Historical retained version
            - paragraph [ref=e272]: This path matched its registered version in the last observation. Showing earlier retained input.
            - paragraph [ref=e273]: Retained text is source material. It has not been approved as application requirements.
            - generic [ref=e274]:
              - text: Retained version
              - combobox "Retained version" [ref=e275]:
                - option "2026-10-27T09:30:00Z · 103e5044d834" [selected]
            - generic [ref=e276]:
              - term [ref=e277]: Original SHA256
              - definition [ref=e278]: 42d41f6623721f82a5b0255df6a700622d53a482e98f4c790fc0dd09038acebf
              - term [ref=e279]: Receipt
              - definition [ref=e280]: 103e5044d834da04ce57fce828210a0b277f924a0340f1e128ae503d3027286c
            - paragraph [ref=e281]:
              - generic [ref=e282]: Text retained
            - paragraph [ref=e283]: qboot-utf8-lines-v1 · 1 retained text unit
            - region "Lines 1–1" [ref=e284]:
              - heading "Lines 1–1" [level=3] [ref=e285]
              - generic [ref=e286]: Outside edit of registered intake.
      - generic [ref=e287]:
        - generic [aria-hidden] [ref=e288]: ❯
        - textbox "Composer" [ref=e289]:
          - /placeholder: Type / for actions
    - generic [ref=e290]:
      - separator "Resize inspector"
      - complementary "Inspector" [ref=e291]:
        - heading "Sources" [level=2] [ref=e293]
        - region "Inspector content" [ref=e294]
  - contentinfo "Status" [ref=e295]:
    - generic [ref=e296]: vision · not started
    - generic [ref=e298]:
      - generic [ref=e299]:
        - generic [ref=e300]: "?"
        - text: help
      - generic [ref=e301]:
        - generic [ref=e302]: ⌘K
        - text: commands
      - generic [ref=e303]:
        - generic [ref=e304]: F6
        - text: focus
      - generic [ref=e305]:
        - generic [ref=e306]: ↑↓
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