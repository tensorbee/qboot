# Instructions

- Following Playwright test failed.
- Explain why, be concise, respect Playwright best practices.
- Provide a snippet of code with the fix, if possible.

# Test info

- Name: restoration.spec.ts >> copied project restoration starts with an explicit preview action
- Location: e2e/restoration.spec.ts:5:1

# Error details

```
Error: expect(received).toEqual(expected) // deep equality

- Expected  - 1
+ Received  + 3

- Array []
+ Array [
+   "color-contrast: h1",
+ ]
```

# Page snapshot

```yaml
- generic [ref=e3]:
  - generic [ref=e5]:
    - generic [ref=e6]: Theme
    - combobox "Theme" [ref=e7]:
      - option "Dark" [selected]
      - option "Light"
      - option "High contrast"
      - option "System"
  - main "Welcome" [ref=e8]:
    - generic [ref=e9]:
      - img "qboot by TensorBee" [ref=e10]
      - heading "Design before code" [level=1] [ref=e31]
      - paragraph [ref=e32]: qboot interviews you, draws back what it understood, and writes the specs a local model builds from.
      - generic [ref=e33]:
        - button "New project… Choose a folder and answer 16 short questions ⌘N" [ref=e34]:
          - generic [ref=e37]:
            - generic [ref=e38]: New project…
            - generic [ref=e39]: Choose a folder and answer 16 short questions
          - generic [ref=e40]: ⌘N
        - button "Open folder… Open an existing qboot project, or drop a folder here ⌘O" [ref=e41]:
          - generic [ref=e44]:
            - generic [ref=e45]: Open folder…
            - generic [ref=e46]: Open an existing qboot project, or drop a folder here
          - generic [ref=e47]: ⌘O
        - button "Restore copied project Preview repairs to a copy's permissions and empty folders" [ref=e48]:
          - generic [ref=e55]:
            - generic [ref=e56]: Restore copied project
            - generic [ref=e57]: Preview repairs to a copy's permissions and empty folders
        - button "Check model connection Run Doctor against the local model server ⌘D" [ref=e58]:
          - generic [ref=e63]:
            - generic [ref=e64]: Check model connection
            - generic [ref=e65]: Run Doctor against the local model server
          - generic [ref=e66]: ⌘D
        - button "Open demo project A read-only sample project midway through design" [ref=e67]:
          - generic [ref=e70]:
            - generic [ref=e71]: Open demo project
            - generic [ref=e72]: A read-only sample project midway through design
      - region "Recent projects" [ref=e75]:
        - heading "Recent" [level=2] [ref=e76]
        - list [ref=e77]:
          - listitem [ref=e78]:
            - button "doc-approvals ~/work/doc-approvals architecture interviewing" [ref=e79]:
              - generic [ref=e80]: doc-approvals
              - generic [ref=e81]: ~/work/doc-approvals
              - generic [ref=e82]:
                - generic [ref=e83]: architecture
                - img "interviewing" [ref=e84]
          - listitem [ref=e86]:
            - button "excel-pii ~/work/excel-pii sprint 0 every layer approved" [ref=e87]:
              - generic [ref=e88]: excel-pii
              - generic [ref=e89]: ~/work/excel-pii
              - generic [ref=e90]:
                - generic [ref=e91]: sprint 0
                - img "every layer approved" [ref=e92]
          - listitem [ref=e95]:
            - button "prototype ~/old/prototype not found" [disabled] [ref=e96]:
              - generic [ref=e97]: prototype
              - generic [ref=e98]: ~/old/prototype
              - generic [ref=e99]: not found
      - paragraph [ref=e101]:
        - generic [ref=e102]: ⌘K
        - text: commands
        - generic [aria-hidden] [ref=e103]: ·
        - generic [ref=e104]: "?"
        - text: help
```

# Test source

```ts
  1  | import AxeBuilder from "@axe-core/playwright";
  2  | import { expect, type Page } from "@playwright/test";
  3  | 
  4  | export const SIZES = {
  5  |   large: { width: 1440, height: 900 },
  6  |   small: { width: 1024, height: 700 },
  7  | } as const;
  8  | 
  9  | export async function openDemo(page: Page, query = "") {
  10 |   await page.goto(`/?window=demo${query}`);
  11 |   await expect(page.getByRole("button", { name: /Architecture · interviewing/ })).toBeVisible();
  12 |   await page.evaluate(() => document.fonts.ready);
  13 | }
  14 | 
  15 | export async function openWelcome(page: Page, query = "") {
  16 |   await page.goto(`/?window=welcome${query}`);
  17 |   await expect(page.getByText("Open demo project")).toBeVisible();
  18 |   await page.evaluate(() => document.fonts.ready);
  19 | }
  20 | 
  21 | /** No serious or critical axe violations (spec/13 §1). */
  22 | export async function expectAccessible(page: Page) {
  23 |   const results = await new AxeBuilder({ page }).analyze();
  24 |   const bad = results.violations.filter((v) => v.impact === "serious" || v.impact === "critical");
> 25 |   expect(bad.map((v) => `${v.id}: ${v.nodes.map((n) => n.target.join(" ")).join(", ")}`)).toEqual(
     |                                                                                           ^ Error: expect(received).toEqual(expected) // deep equality
  26 |     [],
  27 |   );
  28 | }
  29 | 
  30 | /** Nothing scrolls horizontally and nothing is cut off at the window edges. */
  31 | export async function expectNoOverflow(page: Page) {
  32 |   const overflow = await page.evaluate(() => {
  33 |     const doc = document.documentElement;
  34 |     const offenders = [
  35 |       ...document.querySelectorAll<HTMLElement>(".header > *, .status-bar > *, .card, .pane-title"),
  36 |     ]
  37 |       .filter((el) => el.getBoundingClientRect().right > window.innerWidth + 0.5)
  38 |       .map((el) => el.className);
  39 |     return { scroll: doc.scrollWidth - window.innerWidth, offenders };
  40 |   });
  41 |   expect(overflow).toEqual({ scroll: 0, offenders: [] });
  42 | }
  43 | 
```