import { createElement, Fragment, memo, type ReactNode } from "react";
import { parseFragment, type DefaultTreeAdapterTypes } from "parse5";

const formatting = new Set([
  "p", "div", "span", "b", "strong", "i", "em", "s", "del", "u", "mark", "small",
  "sub", "sup", "h1", "h2", "h3", "h4", "h5", "h6", "ol", "ul", "li", "pre", "code",
  "blockquote", "table", "thead", "tbody", "tfoot", "tr", "th", "td", "caption",
]);
const omit = new Set([
  "script", "style", "template", "iframe", "noscript", "object", "embed", "form",
  "audio", "video", "picture", "textarea", "title", "svg", "math",
]);

export function safeWebUrl(raw: string | null | undefined): string | undefined {
  if (!raw || !/^https?:\/\//i.test(raw)) return;
  try {
    const url = new URL(raw);
    if (url.hostname && !url.username && !url.password) return url.href;
  } catch {
    // Keep malformed links as text.
  }
}

// Parse without mounting markup or loading resources. Build new React nodes
// with trusted element names and no attributes copied from the original HTML.
function renderNodes(nodes: DefaultTreeAdapterTypes.ChildNode[], depth = 0): ReactNode {
  if (depth > 100) return null;
  return nodes.map((node, key) => {
    if ("value" in node) return node.value;
    if (!("tagName" in node) || omit.has(node.tagName)) return null;
    const tag = node.tagName;
    if (tag === "br" || tag === "hr") return createElement(tag, { key });
    const children = renderNodes(node.childNodes, depth + 1);
    if (tag === "a") {
      const href = safeWebUrl(node.attrs.find(attr => attr.name === "href")?.value);
      if (href) return <a key={key} href={href} target="_blank" rel="noopener noreferrer">{children}</a>;
    }
    return formatting.has(tag)
      ? createElement(tag, { key }, children)
      : <Fragment key={key}>{children}</Fragment>;
  });
}

export const PostBody = memo(function PostBody({ html }: { html: string }) {
  return <>{renderNodes(parseFragment(html).childNodes)}</>;
});
