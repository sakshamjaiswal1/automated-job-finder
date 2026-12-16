import { test, expect } from "@playwright/test";
for (const width of [390, 1440]) {
  test("review desk " + width, async ({ page }) => {
    await page.setViewportSize({ width, height: 850 });
    let status = "pending";
    const origin = "http://127.0.0.1:8081";
    await page.route("**/api/**", async (route) => {
      if (route.request().method() === "POST") {
        expect(route.request().headers()["x-job-desk"]).toBe("1");
        status = route.request().postDataJSON().status;
        return route.fulfill({ json: true });
      }
      return route.fulfill({
        json: {
          name: "Test User",
          target: 100000,
          jobs: [
            {
              id: 1,
              seen: 1700000000,
              status,
              card: {
                score: 125,
                skills: ["Rust"],
                file: "web.pdf",
                letter: "Example letter",
                job: {
                  date: 1700000000,
                  remote: true,
                  india: true,
                  title: "Backend Engineer",
                  body: "Example role",
                  company: "Example",
                  url: "https://example.org",
                  salary: 120000,
                },
              },
            },
          ],
        },
      });
    });
    await page.goto(origin);
    await page
      .getByPlaceholder("Search roles, companies or skills")
      .fill("rust");
    await page.locator("aside button").first().click();
    await page.getByText("Application draft").click();
    await expect(page.getByText("Example letter")).toBeVisible();
    expect(
      await page.evaluate(() => document.documentElement.scrollWidth),
    ).toBeLessThanOrEqual(width);
    await page.getByRole("button", { name: "Save", exact: true }).click();
    await page.getByRole("button", { name: /Saved.*1/ }).click();
    await expect(page.locator("aside")).toContainText("Backend Engineer");
  });
}
