import os from "node:os";
import path from "node:path";
import { spawn, spawnSync } from "node:child_process";
import { fileURLToPath } from "node:url";

const root = path.dirname(fileURLToPath(import.meta.url));
const binary = path.resolve(root, "src-tauri/target/debug/agent-sync.exe");
const edgeDriver = path.resolve(root, "e2e/driver/msedgedriver.exe");

let tauriDriver;
let exit = false;

export const config = {
  host: "127.0.0.1",
  port: 4444,
  specs: ["./e2e/**/*.spec.js"],
  maxInstances: 1,
  capabilities: [
    {
      maxInstances: 1,
      "tauri:options": {
        application: binary,
      },
    },
  ],
  reporters: ["spec"],
  framework: "mocha",
  mochaOpts: {
    ui: "bdd",
    timeout: 60000,
  },
  waitforTimeout: 10000,
  connectionRetryTimeout: 120000,
  connectionRetryCount: 2,
  logLevel: "info",

  onPrepare() {
    const built = spawnSync(
      "npm",
      ["run", "tauri", "build", "--", "--debug", "--no-bundle"],
      { cwd: root, stdio: "inherit", shell: true },
    );
    if (built.status !== 0) {
      throw new Error("debug Tauri build failed");
    }
  },

  beforeSession() {
    const driver = path.join(os.homedir(), ".cargo", "bin", "tauri-driver.exe");
    tauriDriver = spawn(driver, ["--native-driver", edgeDriver], {
      stdio: ["ignore", "pipe", "pipe"],
    });
    tauriDriver.on("error", (error) => {
      console.error("tauri-driver error:", error);
      process.exit(1);
    });
    tauriDriver.stderr?.on("data", (chunk) => {
      process.stderr.write(chunk);
    });
    tauriDriver.on("exit", (code) => {
      if (!exit) {
        console.error("tauri-driver exited with code:", code);
        process.exit(1);
      }
    });
  },

  afterSession() {
    closeTauriDriver();
  },
};

function closeTauriDriver() {
  exit = true;
  tauriDriver?.kill();
}

process.on("exit", closeTauriDriver);
process.on("SIGINT", () => {
  closeTauriDriver();
  process.exit(1);
});
