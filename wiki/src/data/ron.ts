/** Reads the part of RON (Rusty Object Notation) that the game's data files use. */
export type Ron = string | number | boolean | null | Ron[] | { [key: string]: Ron };

const TOKEN = /\s+|\/\/[^\n]*|"(?:[^"\\]|\\.)*"|-?\d+(?:\.\d+)?|[A-Za-z_]\w*|[()[\]{}:,]/y;

function tokenize(text: string): string[] {
  const tokens: string[] = [];
  TOKEN.lastIndex = 0;
  while (TOKEN.lastIndex < text.length) {
    const at = TOKEN.lastIndex;
    const match = TOKEN.exec(text);
    if (!match) throw new Error(`Unexpected '${text[at]}' at character ${at}`);
    const token = match[0];
    if (!/^(\s|\/\/)/.test(token)) tokens.push(token);
  }
  return tokens;
}

export function parseRon(text: string): Ron {
  const tokens = tokenize(text);
  let next = 0;

  const take = (expected?: string): string => {
    const token = tokens[next++];
    if (token === undefined) throw new Error('The file ends too early');
    if (expected !== undefined && token !== expected) throw new Error(`Expected '${expected}' but found '${token}'`);
    return token;
  };

  /** Items up to the closing token; a comma may follow the last one. */
  const items = <T>(close: string, item: () => T): T[] => {
    const all: T[] = [];
    while (tokens[next] !== close) {
      all.push(item());
      if (tokens[next] !== close) take(',');
    }
    take(close);
    return all;
  };

  const value = (): Ron => {
    const token = take();
    if (token === '[') return items(']', value);
    if (token === '{') {
      const entries = items('}', (): [string, Ron] => {
        const key = value();
        take(':');
        return [String(key), value()];
      });
      return Object.fromEntries(entries);
    }
    if (token === '(') {
      if (tokens[next + 1] !== ':') return items(')', value);
      const fields = items(')', (): [string, Ron] => {
        const name = take();
        take(':');
        return [name, value()];
      });
      return Object.fromEntries(fields);
    }
    if (token === 'true' || token === 'false') return token === 'true';
    if (token === 'None') return null;
    if (token === 'Some') {
      take('(');
      const inner = value();
      take(')');
      return inner;
    }
    if (token.startsWith('"')) return JSON.parse(token) as string;
    if (/^-?\d/.test(token)) return Number(token);
    if (/^[A-Za-z_]/.test(token)) return token; // an enum variant
    throw new Error(`Unexpected '${token}'`);
  };

  const result = value();
  if (next !== tokens.length) throw new Error(`Unexpected '${tokens[next]}' after the end`);
  return result;
}
