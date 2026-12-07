import { describe, expect, it } from "vitest";
import { translate, type MessageKey } from "../i18n";
import { statusNote } from "./status-text";

const zh = (key: MessageKey) => translate("zh", key);

describe("statusNote", () => {
  it("prefers the translated code over the raw backend message", () => {
    expect(
      statusNote(
        {
          enabled: true,
          status: "skipped",
          message: "Target already exists without Agent Sync marker",
          code: "skill_target_unmanaged",
        },
        zh,
      ),
    ).toBe("目标位置已有同名 Skill 且不是本工具管理的，没有覆盖");
  });

  it("keeps the technical message for uncoded errors", () => {
    expect(
      statusNote(
        {
          enabled: false,
          status: "error",
          message: "Permission denied (os error 5)",
        },
        zh,
      ),
    ).toBe("Permission denied (os error 5)");
  });

  it("falls back to the generic skipped hint for legacy state", () => {
    expect(
      statusNote({ enabled: true, status: "skipped", message: "old text" }, zh),
    ).toBe("已勾选，但目标位置已有其他内容，没有写入");
  });

  it("suppresses notes for off/on without a code", () => {
    expect(statusNote({ enabled: false, status: "off" }, zh)).toBeUndefined();
    expect(statusNote({ enabled: true, status: "on" }, zh)).toBeUndefined();
    expect(statusNote(undefined, zh)).toBeUndefined();
  });

  it("shows an informational note for coded on-state hints", () => {
    expect(
      statusNote(
        {
          enabled: true,
          status: "on",
          code: "wsl_mnt_slow",
          message: "WSL target uses files under /mnt",
        },
        zh,
      ),
    ).toBe("目标在 /mnt 下（Windows 盘符），写入会比较慢");
  });
});
