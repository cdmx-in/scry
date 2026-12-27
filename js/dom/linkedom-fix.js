// linkedom puts the real firstChild, nextSibling, cloneNode... on subclasses and leaves stubs that
// return null on Node.prototype. Browsers have them on Node.prototype, and Svelte 5 takes the getters
// from there. Each stub now finds the nearest real one.
import { Node } from 'linkedom';
const base = Node.prototype;
for (const [name, stub] of Object.entries(Object.getOwnPropertyDescriptors(base))) {
  if (name === 'constructor') continue;
  for (const part of ['get', 'set', 'value']) {
    const own = stub[part];
    if (typeof own !== 'function') continue;
    const found = new Map();
    const real = (node) => {
      const kind = Object.getPrototypeOf(node);
      let f = found.get(kind);
      if (!f) {
        for (let p = kind; p && p !== base && !f; p = Object.getPrototypeOf(p)) { const d = Object.getOwnPropertyDescriptor(p, name); f = d && d[part]; }
        found.set(kind, f = f || own);
      }
      return f;
    };
    stub[part] = function (...args) { return real(this).apply(this, args); };
  }
  Object.defineProperty(base, name, stub);
}

// Tells the parser which element a piece of HTML is for.
import { Element } from 'linkedom';
import { parseIn } from './parser.js';
const wrap = (name, part, at) => {
  const property = Object.getOwnPropertyDescriptor(Element.prototype, name), old = property[part];
  property[part] = function (...args) { return parseIn(at(this, args[0]), () => old.apply(this, args)); };
  Object.defineProperty(Element.prototype, name, property);
};
wrap('innerHTML', 'set', (element) => element);
wrap('outerHTML', 'set', (element) => element.parentElement || element);
wrap('insertAdjacentHTML', 'value', (element, where) => (/^(beforebegin|afterend)$/i.test(where) && element.parentElement) || element);

// Its style objects take every name for a property, and fail on one that is a symbol, which Vue asks for.
import { parseHTML } from 'linkedom';
Object.setPrototypeOf(Object.getPrototypeOf(parseHTML('<p></p>').document.createElement('p').style), new Proxy(Map.prototype, { has: (map, key) => typeof key === 'symbol' || key in map }));
