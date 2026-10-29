import { expect, test } from "vitest";
import { projectName } from "./index";

test("projectName returns the project slug", () => {
  expect(projectName()).toBe("{{name}}");
});
