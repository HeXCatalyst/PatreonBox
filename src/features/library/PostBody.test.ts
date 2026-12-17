import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { PostBody } from "./PostBody";

const render = (html: string) => renderToStaticMarkup(createElement(PostBody, { html }));

describe("offline post rendering", () => {
  it("keeps formatting and web links without copying untrusted attributes", () => {
    const output = render('<p style="color:red" onclick="ignored()">A &amp; <b>B</b> ' +
      '<a href="https://example.invalid/?a=1&amp;b=2" download="x">link</a></p>');
    expect(output).toContain("<p>A &amp; <b>B</b>");
    expect(output).toContain('href="https://example.invalid/?a=1&amp;b=2"');
    expect(output).toContain('rel="noopener noreferrer"');
    expect(output).not.toMatch(/style=|onclick|download=/);
  });

  it("omits active content, remote embeds and local file references in old posts", () => {
    const output = render('<p>Keep</p><script>hidden</script><style>hidden</style>' +
      '<iframe src="https://example.invalid/"></iframe><img src="asset://localhost/file">' +
      '<svg><text>hidden</text></svg><form><input></form>');
    expect(output).toBe("<p>Keep</p>");
  });

  it("retains link text but strips non-web links, credentials and malformed URLs", () => {
    for (const href of ["javascript:ignored", "java&#x09;script:ignored", "data:text/plain,hi",
      "file:///private", "asset://localhost/file", "//example.invalid", "https://u:p@example.invalid/"]) {
      expect(render('<a href="' + href + '">read</a>')).toBe("read");
    }
  });
});
