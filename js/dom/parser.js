// Stands in for htmlparser2 inside linkedom, which bundle.sh arranges. That one adds none of the tags
// that a page leaves out, such as <body>, and so loses text. HTML goes through parse5 instead, which is
// the standard's own algorithm, and comes out as the events that linkedom waits for. XML stays with
// htmlparser2.
import { parse, parseFragment, defaultTreeAdapter } from 'parse5';
import { Parser as XmlParser } from 'htmlparser2-itself';

let context = null; // the element whose innerHTML is being set: a <td> counts only inside a <tr>
export const parseIn = (element, act) => { context ??= element; try { return act(); } finally { context = null; } };

export class Parser {
  constructor(on, options) {
    if (options.xmlMode) return new XmlParser(on, options);
    this.on = on;
    this.text = '';
    this.context = context;
    context = null; // page code that runs while the nodes are attached may parse a document of its own
  }
  write(text) { this.text += text; }
  end() {
    const { on, context: at } = this;
    const svg = at && 'ownerSVGElement' in at;
    const root = at
      ? parseFragment(defaultTreeAdapter.createElement(at.localName || 'body', svg ? 'http://www.w3.org/2000/svg' : 'http://www.w3.org/1999/xhtml', []), this.text)
      : parse(this.text);
    // A stack of our own: a page may nest deeper than the engine's stack goes.
    const todo = [root.childNodes.values()];
    while (todo.length) {
      const { value: node, done } = todo[todo.length - 1].next();
      if (done) { todo.pop(); if (todo.length) on.onclosetag(); continue; }
      if (node.nodeName === '#text') on.ontext(node.value);
      else if (node.nodeName === '#comment') on.oncomment(node.data);
      else if (node.nodeName === '#documentType') on.onprocessinginstruction('!doctype', `!doctype ${node.name}`);
      else {
        const attributes = Object.create(null);
        for (const a of node.attrs) attributes[a.prefix ? `${a.prefix}:${a.name}` : a.name] = a.value;
        on.onopentag(node.tagName, attributes);
        todo.push((node.content || node).childNodes.values());
      }
    }
  }
}
