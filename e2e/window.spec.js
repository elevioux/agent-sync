// Drives the real Tauri window (WebView2 via tauri-driver).
// These checks are the ones component tests miss: the dialog plugin and
// the actual click targets in the running window.

describe("Agent Sync window", () => {
  it("renders the shell and resolves the repo path over IPC", async () => {
    await browser.waitUntil(
      async () => (await $("main h1").getText()).length > 0,
      { timeout: 20000, timeoutMsg: "window did not render a view" },
    );
    const nav = await $$("aside nav button");
    expect(nav.length).toBeGreaterThan(0);

    // Bootstrap renders the resolved repo path only after get_state succeeds.
    // A blocked IPC/CSP call leaves the "~/.agent-sync" fallback here.
    await browser.waitUntil(
      async () =>
        (await $('[data-testid="repo-path"]').getText()).trim() !==
        "~/.agent-sync",
      { timeout: 10000, timeoutMsg: "IPC bootstrap did not return state" },
    );
    expect(await $$('[role="alert"]')).toHaveLength(0);
  });

  it("keeps the MCP dialog open on a backdrop click and closes from the close button", async () => {
    await $('[role="tab"]=MCP').click();
    await $('button=Add MCP').click();
    const dialog = await $('[role="dialog"]');
    await dialog.waitForDisplayed();

    const overlay = await $('[data-testid="modal-overlay"]');
    await browser
      .action("pointer")
      .move({ origin: overlay, x: 8, y: 8 })
      .down()
      .up()
      .perform();
    await expect(dialog).toBeDisplayed();

    await $('[data-testid="modal-close"]').click();
    await dialog.waitForDisplayed({ reverse: true });
  });

  it("opens an agent view and lists the read-only external assets", async () => {
    const agentButton = await $("aside nav button:nth-of-type(2)");
    if (await agentButton.isExisting()) {
      await agentButton.click();
    }
    await expect($("main h1")).toBeDisplayed();
    await $('[role="tab"]=MCP').click();
    await expect($('[data-testid="external-assets"]')).toBeDisplayed();
  });
});
