// Compares the stand-in with Node's own Intl.
import fs from 'node:fs'; import vm from 'node:vm';
const real = Intl; const box = vm.createContext({ }); vm.runInContext('delete globalThis.Intl', box);
vm.runInContext(fs.readFileSync(process.argv[2], 'utf8'), box); const fake = vm.runInContext('Intl', box);
let bad = 0, n = 0; const nb = (s) => String(s).replace(/[\u202f\u00a0\u2009]/g, ' ');
const eq = (what, a, b) => { n++; if (nb(a) !== nb(b)) { bad++; console.log(what, '| ours', a, '| real', b); } };
for (const o of [{}, { notation: 'compact' }, { notation: 'compact', maximumFractionDigits: 1 }, { style: 'percent' }, { style: 'currency', currency: 'USD' }, { style: 'currency', currency: 'INR', maximumFractionDigits: 0 }, { maximumFractionDigits: 1 }, { minimumFractionDigits: 2 }, { maximumSignificantDigits: 3 }, { notation: 'compact', compactDisplay: 'long' }, { signDisplay: 'always' }, { useGrouping: false }])
  for (const v of [0, 1, -1, 0.5, 12.345, 999, 1234, 99950, 999999, 1234567.891, 3746530525, -45000]) eq(JSON.stringify(o) + v, new fake.NumberFormat('en-US', o).format(v), new real.NumberFormat('en-US', o).format(v));
const d = new Date('2026-03-07T21:05:09Z'), e = new Date('2026-12-27T00:30:00Z');
for (const o of [{}, { dateStyle: 'full' }, { dateStyle: 'long' }, { dateStyle: 'medium' }, { dateStyle: 'short' }, { timeStyle: 'short' }, { timeStyle: 'medium' }, { dateStyle: 'medium', timeStyle: 'short' }, { dateStyle: 'long', timeStyle: 'short' }, { month: 'long', year: 'numeric' }, { month: 'short', day: 'numeric' }, { weekday: 'long' }, { weekday: 'short', month: 'short', day: 'numeric', year: 'numeric' }, { year: 'numeric', month: '2-digit', day: '2-digit' }, { hour: 'numeric', minute: '2-digit' }, { hour: '2-digit', minute: '2-digit', hour12: false }, { year: 'numeric' }, { month: 'numeric', day: 'numeric', hour: 'numeric', minute: 'numeric' }, { hour: 'numeric' }, { month: 'long' }, { weekday: 'long', hour: 'numeric' }])
  for (const x of [d, e]) eq(JSON.stringify(o), new fake.DateTimeFormat('en-US', o).format(+x), new real.DateTimeFormat('en-US', { ...o, timeZone: 'UTC' }).format(x));
for (const [v, u, o] of [[-1, 'day', {}], [-3, 'days', {}], [2, 'hour', {}], [-1, 'day', { numeric: 'auto' }], [1, 'month', { numeric: 'auto' }], [0, 'day', { numeric: 'auto' }], [-1200, 'year', {}], [0, 'second', { numeric: 'auto' }]]) eq(`rel ${v} ${u}`, new fake.RelativeTimeFormat('en', o).format(v, u), new real.RelativeTimeFormat('en', o).format(v, u));
for (const l of [['a'], ['a', 'b'], ['a', 'b', 'c']]) for (const o of [{}, { type: 'disjunction' }]) eq('list', new fake.ListFormat('en', o).format(l), new real.ListFormat('en', o).format(l));
for (const x of [1, 2, 3, 4, 11, 12, 13, 21, 22, 23, 101, 111]) for (const o of [{}, { type: 'ordinal' }]) eq('plural', new fake.PluralRules('en', o).select(x), new real.PluralRules('en', o).select(x));
console.log(n, 'compared,', bad, 'differ');
