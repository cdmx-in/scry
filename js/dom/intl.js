// QuickJS has no Intl. This is the American English of it, in UTC, whatever language or time zone the
// page asks for.
if (!globalThis.Intl) {
  const months = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
  const weekdays = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
  const signs = { USD: '$', EUR: '€', GBP: '£', INR: '₹', JPY: '¥', CNY: 'CN¥', KRW: '₩', AUD: 'A$', CAD: 'CA$', BRL: 'R$' };
  const scales = { short: ['', 'K', 'M', 'B', 'T'], long: ['', ' thousand', ' million', ' billion', ' trillion'] };

  const number = (n, o = {}) => {
    let v = Math.abs(Number(o.style === 'percent' ? n * 100 : n));
    if (!Number.isFinite(v)) return Number.isNaN(v) ? 'NaN' : n < 0 ? '-∞' : '∞';
    let scale = '';
    let digits;
    if (o.notation === 'compact') {
      let step = 0;
      while (v >= 999.5 && step < 4) { v /= 1000; step++; }
      scale = scales[o.compactDisplay === 'long' ? 'long' : 'short'][step];
      if (o.maximumFractionDigits === undefined) digits = String(v < 100 ? Number(v.toPrecision(2)) : Math.round(v));
    }
    if (o.maximumSignificantDigits) digits = String(Number(v.toPrecision(Math.min(21, o.maximumSignificantDigits))));
    const usual = o.style === 'currency' ? (['JPY', 'KRW'].includes(o.currency) ? 0 : 2) : 0;
    const least = o.minimumFractionDigits ?? Math.min(usual, o.maximumFractionDigits ?? usual);
    const most = Math.max(least, o.maximumFractionDigits ?? (o.style === 'currency' ? usual : o.style === 'percent' ? 0 : 3));
    let [whole, fraction = ''] = (digits ?? v.toFixed(Math.min(100, most))).split('.');
    if (digits === undefined) fraction = fraction.replace(/0+$/, '').padEnd(least, '0');
    whole = whole.padStart(o.minimumIntegerDigits ?? 1, '0');
    if (o.useGrouping !== false) whole = whole.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
    const sign = n < 0 ? '-' : o.signDisplay === 'always' || (o.signDisplay === 'exceptZero' && n > 0) ? '+' : '';
    const before = o.style === 'currency' ? signs[o.currency] ?? `${o.currency} ` : '';
    const after = o.style === 'percent' ? '%' : o.style === 'unit' ? ` ${o.unit}` : '';
    return sign + before + whole + (fraction ? `.${fraction}` : '') + scale + after;
  };

  const styles = {
    date: { full: { weekday: 'long', month: 'long', day: 'numeric', year: 'numeric' }, long: { month: 'long', day: 'numeric', year: 'numeric' }, medium: { month: 'short', day: 'numeric', year: 'numeric' }, short: { month: 'numeric', day: 'numeric', year: '2-digit' } },
    time: { full: { hour: 'numeric', minute: '2-digit', second: '2-digit', timeZoneName: 'short' }, long: { hour: 'numeric', minute: '2-digit', second: '2-digit', timeZoneName: 'short' }, medium: { hour: 'numeric', minute: '2-digit', second: '2-digit' }, short: { hour: 'numeric', minute: '2-digit' } },
  };
  const day = ['weekday', 'year', 'month', 'day'], clock = ['hour', 'minute', 'second', 'fractionalSecondDigits'];
  // The parts of a date, as formatToParts gives them.
  const dateParts = (d, options = {}, fallback = 'date') => {
    const at = new Date(d === undefined ? Date.now() : d);
    if (Number.isNaN(at.getTime())) throw new RangeError('Invalid time value');
    let o = { ...options, ...styles.date[options.dateStyle], ...styles.time[options.timeStyle] };
    if (![...day, ...clock].some((k) => o[k] !== undefined)) {
      if (fallback !== 'time') o = { ...o, month: 'numeric', day: 'numeric', year: 'numeric' };
      if (fallback !== 'date') o = { ...o, hour: 'numeric', minute: '2-digit', second: '2-digit' };
    }
    const two = (n) => String(n).padStart(2, '0');
    const cut = (name, style) => (style === 'long' ? name : style === 'narrow' ? name[0] : name.slice(0, 3));
    const out = [];
    const add = (type, value, between) => { if (out.length) out.push({ type: 'literal', value: between }); out.push({ type, value }); };
    const words = o.month && !['numeric', '2-digit'].includes(o.month);
    if (o.weekday) add('weekday', cut(weekdays[at.getUTCDay()], o.weekday), '');
    if (o.month) add('month', words ? cut(months[at.getUTCMonth()], o.month) : o.month === '2-digit' ? two(at.getUTCMonth() + 1) : String(at.getUTCMonth() + 1), ', ');
    if (o.day) add('day', o.day === '2-digit' ? two(at.getUTCDate()) : String(at.getUTCDate()), words ? ' ' : o.month ? '/' : ' ');
    if (o.year) add('year', o.year === '2-digit' ? two(at.getUTCFullYear() % 100) : String(at.getUTCFullYear()), words ? (o.day ? ', ' : ' ') : o.month ? '/' : ', ');
    if (o.hour !== undefined) {
      const half = o.hour12 ?? (o.hourCycle ? o.hourCycle.startsWith('h1') : true);
      const h = half ? at.getUTCHours() % 12 || 12 : at.getUTCHours();
      add('hour', o.hour === '2-digit' || !half ? two(h) : String(h), ['full', 'long'].includes(options.dateStyle) ? ' at ' : ', ');
      if (o.minute !== undefined) add('minute', two(at.getUTCMinutes()), ':');
      if (o.second !== undefined) add('second', two(at.getUTCSeconds()), ':');
      if (half) add('dayPeriod', at.getUTCHours() < 12 ? 'AM' : 'PM', ' ');
    } else {
      if (o.minute !== undefined) add('minute', String(at.getUTCMinutes()), ', ');
      if (o.second !== undefined) add('second', o.minute !== undefined ? two(at.getUTCSeconds()) : String(at.getUTCSeconds()), ':');
    }
    if (o.timeZoneName) add('timeZoneName', 'UTC', ' ');
    return out;
  };
  const date = (d, o, fallback) => dateParts(d, o, fallback).map((p) => p.value).join('');

  const relative = (v, o, unit) => {
    const name = String(unit).replace(/s$/, '');
    // Seconds, minutes and hours have no "last" or "next", only a word for none at all.
    const near = { day: ['yesterday', 'today', 'tomorrow'], second: [, 'now'], minute: [, 'this minute'], hour: [, 'this hour'] }[name]
      ?? [`last ${name}`, `this ${name}`, `next ${name}`];
    if (o.numeric === 'auto' && near[v + 1] !== undefined) return near[v + 1];
    const text = `${number(Math.abs(v))} ${name}${Math.abs(v) === 1 ? '' : 's'}`;
    return v < 0 || Object.is(v, -0) ? `${text} ago` : `in ${text}`;
  };
  const list = (items, o) => {
    const all = [...items].map(String);
    const word = o.type === 'unit' ? '' : o.type === 'disjunction' ? 'or ' : 'and ';
    return all.length < 3 && word ? all.join(` ${word}`) : `${all.slice(0, -1).join(', ')}, ${word}${all.at(-1)}`;
  };
  const plural = (n, o) => {
    if (o.type !== 'ordinal') return n === 1 ? 'one' : 'other';
    const teen = n % 100 > 10 && n % 100 < 14;
    return (!teen && { 1: 'one', 2: 'two', 3: 'few' }[n % 10]) || 'other';
  };

  // Called with or without `new`, as the older ones may be.
  const kind = (methods) => function Format(locales, options = {}) {
    const self = new.target ? this : Object.create(Format.prototype);
    const o = { ...options };
    for (const [name, method] of Object.entries(methods)) self[name] = (...args) => method(o, ...args);
    self.resolvedOptions = () => ({ locale: 'en-US', timeZone: 'UTC', calendar: 'gregory', numberingSystem: 'latn', ...o, ...(o.timeZone ? { timeZone: 'UTC' } : {}) });
    return self;
  };
  const range = (format) => (o, a, b) => `${format(a, o)} – ${format(b, o)}`;
  const literal = (format) => (o, ...args) => [{ type: 'literal', value: format(args[0], o, args[1]) }];
  const Intl = {
    NumberFormat: kind({ format: (o, v) => number(v, o), formatToParts: literal(number), formatRange: range(number) }),
    DateTimeFormat: kind({ format: (o, v) => date(v, o), formatToParts: (o, v) => dateParts(v, o), formatRange: range(date) }),
    RelativeTimeFormat: kind({ format: (o, v, unit) => relative(v, o, unit), formatToParts: literal(relative) }),
    ListFormat: kind({ format: (o, v) => list(v, o), formatToParts: literal(list) }),
    PluralRules: kind({ select: (o, n) => plural(n, o) }),
    Collator: kind({ compare: (o, a, b) => {
      [a, b] = [String(a), String(b)];
      if (o.numeric && /^\d+$/.test(a) && /^\d+$/.test(b)) return Math.sign(a - b);
      const [x, y] = [a.toLowerCase(), b.toLowerCase()];
      return x < y ? -1 : x > y ? 1 : o.sensitivity === 'base' || o.sensitivity === 'accent' ? 0 : a < b ? 1 : a > b ? -1 : 0;
    } }),
    DisplayNames: kind({ of: (o, code) => String(code) }),
    Segmenter: kind({ segment: (o, s) => {
      const parts = o.granularity === 'word' ? String(s).match(/[\p{L}\p{N}_']+|[^\p{L}\p{N}_']/gu) ?? [] : [...String(s)];
      let index = 0;
      return parts.map((segment) => { const at = index; index += segment.length; return { segment, index: at, isWordLike: /[\p{L}\p{N}]/u.test(segment) }; });
    } }),
    Locale: class { constructor(tag) { this.baseName = String(tag); [this.language, this.region] = this.baseName.split('-'); } toString() { return this.baseName; } maximize() { return this; } minimize() { return this; } },
    getCanonicalLocales: (l) => [].concat(l || []),
    supportedValuesOf: () => [],
  };
  for (const format of Object.values(Intl)) if (typeof format === 'function' && !format.supportedLocalesOf) format.supportedLocalesOf = (l) => [].concat(l || []);
  Object.defineProperty(globalThis, 'Intl', { value: Intl, writable: true, configurable: true });

  // The engine's own versions of these write numbers without commas, and dates in a form of its own.
  const own = (proto, name, value) => Object.defineProperty(proto, name, { value, writable: true, configurable: true });
  own(Number.prototype, 'toLocaleString', function toLocaleString(l, o) { return number(Number(this), o); });
  own(BigInt.prototype, 'toLocaleString', function toLocaleString(l, o) { return number(Number(this), o); });
  const shown = (fallback) => function toLocaleString(l, o) { return Number.isNaN(this.getTime()) ? 'Invalid Date' : date(this, o, fallback); };
  own(Date.prototype, 'toLocaleString', shown('both'));
  own(Date.prototype, 'toLocaleDateString', shown('date'));
  own(Date.prototype, 'toLocaleTimeString', shown('time'));
}
