import { defaultKeymap } from "@codemirror/commands";
import { css } from "@codemirror/lang-css";
import { html } from "@codemirror/lang-html";
import { javascript } from "@codemirror/lang-javascript";
import { json } from "@codemirror/lang-json";
import { foldGutter, HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language";
import { search, searchKeymap } from "@codemirror/search";
import { EditorState, type Extension } from "@codemirror/state";
import { EditorView, highlightActiveLine, keymap, lineNumbers } from "@codemirror/view";
import { tags } from "@lezer/highlight";

import { extension, looksLikePath } from "../lib/files";
import { t } from "../lib/i18n.svelte";

const theme = EditorView.theme(
  {
    "&": { height: "100%", backgroundColor: "transparent", color: "var(--text)", fontSize: "12.5px" },
    "&.cm-focused": { outline: "none" },
    ".cm-scroller": { fontFamily: "var(--mono)", lineHeight: "1.6", fontVariantLigatures: "none" },
    ".cm-content": { padding: "10px 0", userSelect: "text", cursor: "text" },
    ".cm-gutters": { backgroundColor: "var(--bg)", color: "#4c4c4c", border: "0", paddingLeft: "8px" },
    ".cm-activeLine": { backgroundColor: "#ffffff08" },
    ".cm-activeLineGutter": { backgroundColor: "transparent", color: "var(--dim)" },
    "&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground": {
      backgroundColor: "#264a80",
    },
    ".cm-panels": { backgroundColor: "#0c0c0c", color: "var(--text)", borderColor: "var(--line)" },
    ".cm-panel.cm-search": { padding: "8px 12px", fontFamily: "var(--sans)" },
    ".cm-textfield": { border: "1px solid var(--line-strong)", borderRadius: "6px", backgroundColor: "#000" },
    ".cm-button": { border: "1px solid var(--line-strong)", borderRadius: "6px", background: "var(--active)" },
    ".cm-searchMatch": { backgroundColor: "#e3b34140" },
    ".cm-searchMatch-selected": { backgroundColor: "#e3b34190" },
    ".cm-foldPlaceholder": { background: "var(--active)", border: "0", color: "var(--dim)", padding: "0 6px" },
    ".cm-changedLine": { backgroundColor: "#8fb93e1a !important" },
    ".cm-changedText": { background: "#8fb93e40 !important" },
    ".cm-deletedChunk": { backgroundColor: "#f0616d1a !important" },
    ".cm-deletedChunk .cm-deletedText": { background: "#f0616d40 !important" },
    ".cm-collapsedLines": { background: "#0e0e0e", color: "var(--faint)" },
  },
  { dark: true },
);

const colors = HighlightStyle.define([
  { tag: [tags.keyword, tags.modifier, tags.operatorKeyword], color: "#c792ea" },
  { tag: [tags.string, tags.special(tags.string), tags.regexp], color: "#a5d177" },
  { tag: [tags.number, tags.bool, tags.null, tags.atom, tags.unit, tags.color], color: "#f0a35e" },
  { tag: [tags.comment, tags.meta], color: "#5f6672", fontStyle: "italic" },
  { tag: [tags.propertyName, tags.attributeName], color: "#6aa5ff" },
  { tag: [tags.function(tags.variableName), tags.function(tags.propertyName)], color: "#82c7ff" },
  { tag: [tags.tagName, tags.className, tags.typeName, tags.heading], color: "#ff8a80" },
  { tag: [tags.punctuation, tags.operator, tags.bracket], color: "#8b93a1" },
]);

/** `key=value` files with `#` comments: `.loc`, `.ini`. */
const pairs = StreamLanguage.define<{ value: boolean }>({
  startState: () => ({ value: false }),
  token(stream, state) {
    if (stream.sol()) {
      state.value = false;
      if (stream.match(/^\s*[#;].*/)) return "comment";
      if (stream.match(/^\s*\[.*\]/)) return "typeName";
    }
    if (!state.value) {
      if (stream.match(/^[^=]+(?==)/)) return "propertyName";
      if (stream.eat("=")) {
        state.value = true;
        return "operator";
      }
      stream.skipToEnd();
      return null;
    }
    if (stream.match(/^(\{[^}]*\}|<[^>]*>|\\n)/)) return "number";
    stream.next();
    stream.eatWhile(/[^{<\\]/);
    return null;
  },
});

function language(path: string): Extension {
  switch (extension(path)) {
    case "js":
      return javascript();
    case "ts":
      return javascript({ typescript: true });
    case "css":
    case "less":
      return css();
    case "html":
    case "svg":
    case "xml":
      return html();
    case "json":
      return json();
    case "loc":
    case "ini":
      return pairs;
    default:
      return [];
  }
}

/** Texts of the editor itself; `$` stands for a number. */
const phrases = () => ({
  "$ unchanged lines": t("editor.unchanged", { count: "$" }),
  Find: t("editor.find"),
  next: t("editor.next"),
  previous: t("editor.previous"),
  all: t("editor.all"),
  "match case": t("editor.case"),
  regexp: t("editor.regexp"),
  "by word": t("editor.word"),
});

/** Extensions of every read-only editor. `follow` is called for a Ctrl+click on a quoted path. */
export function viewer(path: string, follow?: (path: string) => void): Extension {
  return [
    EditorState.readOnly.of(true),
    EditorState.phrases.of(phrases()),
    EditorView.contentAttributes.of({ spellcheck: "false" }),
    lineNumbers(),
    foldGutter(),
    highlightActiveLine(),
    search({ top: true }),
    keymap.of([...searchKeymap, ...defaultKeymap]),
    theme,
    syntaxHighlighting(colors),
    language(path),
    EditorView.domEventHandlers({
      mousedown(event, view) {
        const at = view.posAtCoords({ x: event.clientX, y: event.clientY });
        if (!event.ctrlKey || !follow || at === null) return false;
        const line = view.state.doc.lineAt(at);
        const before = line.text.slice(0, at - line.from).search(/[^"'`()\s]*$/);
        const text = /^[^"'`()\s]*/.exec(line.text.slice(before))![0].replaceAll("\\\\", "\\");
        if (!looksLikePath(text)) return false;
        follow(text);
        return true;
      },
    }),
  ];
}
