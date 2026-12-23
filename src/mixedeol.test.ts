// @vitest-environment jsdom
import { afterEach, describe, expect, it } from "vitest";
import { commonLineEnding, showMixedLineEndingChoice } from "./mixedeol";

afterEach(() => {
  document.body.innerHTML = "";
});

describe("commonLineEnding", () => {
  it("names the one most lines have, or none on a tie or when it is CR", () => {
    expect(commonLineEnding({ lf: 3, crlf: 1, cr: 0 })).toBe("LF");
    expect(commonLineEnding({ lf: 1, crlf: 3, cr: 0 })).toBe("CRLF");
    expect(commonLineEnding({ lf: 2, crlf: 2, cr: 0 })).toBeNull();
    expect(commonLineEnding({ lf: 1, crlf: 0, cr: 9 })).toBeNull();
  });
});

describe("showMixedLineEndingChoice", () => {
  const buttons = () => [...document.querySelectorAll("button")];

  it("starts on Cancel and returns the chosen line ending", async () => {
    const choice = showMixedLineEndingChoice("a.txt", "CRLF");
    expect(document.activeElement).toBe(buttons()[0]);
    expect(document.body.textContent).toContain("a.txt");
    expect(document.querySelectorAll("p")).toHaveLength(2);
    buttons()[2].click();
    expect(await choice).toBe("CRLF");
    expect(document.querySelector(".confirm-overlay")).toBeNull();
  });

  it("treats Escape as cancel, and shows no hint without one", async () => {
    const choice = showMixedLineEndingChoice("a.txt", null);
    expect(document.querySelectorAll("p")).toHaveLength(1);
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    expect(await choice).toBeNull();
  });
});
