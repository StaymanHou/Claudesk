// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { renderToStaticMarkup } from "react-dom/server";
import { Filmstrip } from "../Filmstrip";
import type { FilmstripTile } from "../filmstripTiles";

// The row divider before slot 6 (inbox 2026-12-18-claudesk-companion-m5, operator ask
// 2026-12-17). Rendered, not regex'd: the question is where the DOM puts it, in both modes.

const noop = () => {};

const tilesNamed = (names: string[]): FilmstripTile[] =>
  names.map((n, i) => ({
    id: `id-${n}`,
    project_path: `/p/${n}`,
    display_name: n,
    active: i === 0,
  }));

const N = (count: number) =>
  Array.from({ length: count }, (_, i) => `w${i + 1}`);

const render = (tiles: FilmstripTile[], collapsed: boolean) => {
  const d = document.implementation.createHTMLDocument("");
  d.body.innerHTML = renderToStaticMarkup(
    <Filmstrip
      tiles={tiles}
      statusFor={() => "idle"}
      collapsed={collapsed}
      onToggleCollapsed={noop}
      onPromote={noop}
      onReorder={noop}
      onAddWorkspace={noop}
      onOpenDashboard={noop}
      onClose={noop}
      onPauseClose={noop}
    />,
  );
  return d.querySelector<HTMLElement>('[data-testid="filmstrip"]')!;
};

/** The strip's children as a sequence: a tile's/pill's workspace name, or "|" for the divider. */
const sequence = (strip: HTMLElement): string[] =>
  Array.from(strip.children).flatMap((el) => {
    if (el.matches('[data-testid="filmstrip-row-divider"]')) return ["|"];
    const id = (el as HTMLElement).dataset.id;
    return id ? [id.replace(/^id-/, "")] : [];
  });

describe.each([
  ["expanded", false],
  ["collapsed", true],
])("the filmstrip row divider (%s)", (_mode, collapsed) => {
  it("is absent with five workspaces open", () => {
    expect(sequence(render(tilesNamed(N(5)), collapsed))).toEqual(N(5));
  });

  it("sits between the 5th and 6th tile once a 6th is open", () => {
    expect(sequence(render(tilesNamed(N(6)), collapsed))).toEqual([
      ...N(5),
      "|",
      "w6",
    ]);
  });

  it("appears exactly once with nine open", () => {
    const seq = sequence(render(tilesNamed(N(9)), collapsed));
    expect(seq.filter((s) => s === "|")).toHaveLength(1);
    expect(seq.indexOf("|")).toBe(5);
  });

  it("stays at the slot, not with a workspace, after a reorder", () => {
    // w6 dragged to the front: the divider still follows the 5th tile, now w4.
    const reordered = ["w6", "w1", "w2", "w3", "w4", "w5", "w7"];
    expect(sequence(render(tilesNamed(reordered), collapsed))).toEqual([
      "w6",
      "w1",
      "w2",
      "w3",
      "w4",
      "|",
      "w5",
      "w7",
    ]);
  });

  it("is decorative and invisible to the drag hit-test", () => {
    const div = render(tilesNamed(N(6)), collapsed).querySelector<HTMLElement>(
      '[data-testid="filmstrip-row-divider"]',
    )!;
    expect(div.getAttribute("aria-hidden")).toBe("true");
    expect(div.hasAttribute("data-tile-index")).toBe(false);
    expect(div.hasAttribute("data-id")).toBe(false);
  });
});
