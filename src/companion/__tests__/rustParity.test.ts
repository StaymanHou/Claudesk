import { readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { NAMED_KEYS } from "../namedKeys";
import { NETWORK_LABEL_MAX_CHARS } from "../phoneSheetModel";

// The companion link's constants that exist on both sides, read from the Rust source so neither
// copy can move alone. Each declaration must be found exactly once, or the test is reading nothing.

const rust = (file: string) =>
  readFileSync(
    join(__dirname, "../../../src-tauri/src/companion_link", file),
    "utf8",
  );

function only(src: string, re: RegExp): string {
  const found = [...src.matchAll(re)];
  expect(found.length, String(re)).toBe(1);
  return found[0][1];
}

describe("constants shared with src-tauri/src/companion_link", () => {
  it("the named keys are Rust's NAMED_KEYS", () => {
    const body = only(
      rust("protocol.rs"),
      /^pub const NAMED_KEYS: &\[&str\] = &\[([^\]]*)\];/gm,
    );
    const keys = [...body.matchAll(/"([^"]*)"/g)].map((m) => m[1]);
    expect([...NAMED_KEYS].sort()).toEqual(keys.sort());
  });

  it("the network name's cap is Rust's NETWORK_LABEL_MAX_CHARS", () => {
    const cap = only(
      rust("networks.rs"),
      /^pub const NETWORK_LABEL_MAX_CHARS: usize = (\d+);/gm,
    );
    expect(NETWORK_LABEL_MAX_CHARS).toBe(Number(cap));
  });
});
