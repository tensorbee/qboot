// Line tokenizer for the TOML and JSON viewers (spec/09 §5.14). Monochrome:
// tokens differ by weight and grey level, not hue (spec/09 §2).

export type TokenClass = "key" | "string" | "number" | "literal" | "comment" | "header" | "punct";

export interface Token {
  text: string;
  cls: TokenClass | null;
}

const NUMBER = /^-?(?:0x[0-9a-fA-F_]+|\d[\d_]*(?:\.\d+)?(?:[eE][+-]?\d+)?)/;
const LITERAL = /^(?:true|false|null|inf|nan)\b/;

/** Split one line into tokens. `lang` is the file kind. */
export function tokenize(line: string, lang: "toml" | "json"): Token[] {
  const out: Token[] = [];
  const push = (text: string, cls: TokenClass | null) => {
    const last = out[out.length - 1];
    if (last && last.cls === cls) last.text += text;
    else out.push({ text, cls });
  };
  const trimmed = line.trimStart();
  if (lang === "toml" && trimmed.startsWith("[")) {
    const indent = line.slice(0, line.length - trimmed.length);
    if (indent) push(indent, null);
    const end = trimmed.indexOf("#");
    if (end >= 0) {
      push(trimmed.slice(0, end), "header");
      push(trimmed.slice(end), "comment");
    } else push(trimmed, "header");
    return out;
  }
  let i = 0;
  // TOML: the key is everything before the first `=` outside a string.
  let keyDone = lang === "json";
  while (i < line.length) {
    const rest = line.slice(i);
    const c = line[i] ?? "";
    if (lang === "toml" && c === "#") {
      push(rest, "comment");
      break;
    }
    if (c === '"' || (lang === "toml" && c === "'")) {
      let j = i + 1;
      while (j < line.length && line[j] !== c) j += line[j] === "\\" && c === '"' ? 2 : 1;
      const text = line.slice(i, Math.min(j + 1, line.length));
      // JSON: a string followed by `:` is a key.
      const after = line.slice(i + text.length).trimStart();
      const isKey = (lang === "json" && after.startsWith(":")) || (lang === "toml" && !keyDone);
      push(text, isKey ? "key" : "string");
      i += text.length;
      continue;
    }
    if (lang === "toml" && !keyDone) {
      if (c === "=") {
        keyDone = true;
        push(c, "punct");
      } else push(c, /\s/.test(c) ? null : "key");
      i += 1;
      continue;
    }
    const num = NUMBER.exec(rest);
    if (num && (i === 0 || !/[\w-]/.test(line[i - 1] ?? ""))) {
      push(num[0], "number");
      i += num[0].length;
      continue;
    }
    const lit = LITERAL.exec(rest);
    if (lit) {
      push(lit[0], "literal");
      i += lit[0].length;
      continue;
    }
    push(c, /[{}[\],:=]/.test(c) ? "punct" : null);
    i += 1;
  }
  return out;
}
