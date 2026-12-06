// Drives the real Tauri window (WebView2 via tauri-driver).
// These checks are the ones component tests miss: the dialog plugin and
// the actual click targets in the running window.

describe("Agent Sync window", () => {
  it("shows Library, Agents, and Projects", async () => {
    await browser.waitUntil(
      async () => (await $("h1").getText()) === "Library",
      { timeout: 20000, timeoutMsg: "window did not render Library" },
    );
    await expect($("button=Library")).toBeDisplayed();
    await expect($("button=Agents")).toBeDisplayed();
    await expect($("button=Projects")).toBeDisplayed();
  });

  it("keeps Add MCP open on a backdrop click and closes from the close button", async () => {
    await $("button=MCP").click();
    await $("button=Add MCP").click();
    const dialog = await $('[role="dialog"]');
    await dialog.waitForDisplayed();

    const backdrop = await $(".dialog-backdrop");
    await browser
      .action("pointer")
      .move({ origin: backdrop, x: 8, y: 8 })
      .down()
      .up()
      .perform();
    await expect(dialog).toBeDisplayed();

    await $('button[aria-label="Close"]').click();
    await dialog.waitForDisplayed({ reverse: true });
  });

  it("opens Agents and shows the read-only list", async () => {
    await $("button=Agents").click();
    await expect($("h1=Agents")).toBeDisplayed();
    await $("button=MCP").click();
    await expect($("h2=Already on agent")).toBeDisplayed();
  });
});
