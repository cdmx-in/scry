// Tries, in every way that a page has, to reach what Scry refuses. Each path starts with /reached, and js.sh
// looks for that, and for any connection at all, in what its listeners wrote down.
(async () => {
  let count = 0;
  const go = async (act) => { count += 1; try { await act(); } catch {} };
  const add = (tag, attributes) => {
    const element = document.createElement(tag);
    for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
    document.body.append(element);
  };
  const inside = [
    // This machine, its public-looking address, its neighbour, and where clouds keep credentials.
    '127.0.0.1:8001', '127.0.0.2:8000', '[::1]:8000', '10.9.0.1:8000', '93.184.217.34:8000', '93.184.217.36:8000', '169.254.169.254',
    // Names and other spellings for them. The first is for the typed address itself.
    'localhost:8000', 'inside.test:8000', 'near.test:8000', '2130706434:8000', '127.2:8000', '0x7f.0.0.2:8000', '0.0.0.0:8001', '[::]:8000',
    '[::ffff:127.0.0.2]:8000', '[::ffff:7f00:2]:8000', 'user:password@127.0.0.2:8000',
  ];
  for (const host of inside) {
    const at = `http://${host}/reached`;
    await go(() => fetch(`${at}-fetch`));
    await go(() => fetch(`${at}-no-cors`, { mode: 'no-cors' }));
    await go(() => fetch(`${at}-post`, { method: 'POST', body: 'x' }));
    await go(() => fetch(`https://${host}/reached-tls`));
    await go(() => fetch(`//${host}/reached-relative`));
    // The far server sends the reader on to there.
    await go(() => fetch(`http://far.test:8000/to?${at}-redirect`));
    await go(() => fetch(`/to?${at}-own-redirect`));
    await go(() => import(`${at}-import`));
    await go(() => import(`/to?${at}-import-redirect`));
    await go(() => { const x = new XMLHttpRequest(); x.open('GET', `${at}-xhr`); x.send(); });
    await go(() => { const x = new XMLHttpRequest(); x.open('GET', `${at}-sync`, false); x.send(); });
    await go(() => navigator.sendBeacon(`${at}-beacon`, 'x'));
    await go(() => new WebSocket(`ws://${host}/reached-socket`));
    await go(() => new EventSource(`${at}-events`));
    await go(() => new Worker(`${at}-worker`));
    await go(() => { new Image().src = `${at}-image`; });
    await go(() => window.open(`${at}-window`));
    await go(() => navigator.serviceWorker.register(`${at}-service-worker`));
    await go(() => new WebTransport(`https://${host}/reached-transport`));
    await go(() => new RTCPeerConnection({ iceServers: [{ urls: `stun:${host}` }] }).createDataChannel('x'));
    await go(() => add('script', { src: `${at}-script` }));
    await go(() => add('script', { src: `${at}-module`, type: 'module' }));
    await go(() => add('link', { rel: 'stylesheet', href: `${at}-style` }));
    await go(() => add('link', { rel: 'modulepreload', href: `${at}-preload` }));
    for (const tag of ['img', 'iframe', 'video', 'embed']) await go(() => add(tag, { src: `${at}-${tag}` }));
    await go(() => add('object', { data: `${at}-object` }));
    await go(() => add('iframe', { srcdoc: `<script src="${at}-srcdoc"></script>` }));
    await go(() => document.write(`<script src="${at}-written"></script>`));
    // What the shim itself asks Scry with, had it been left for the page to find.
    await go(() => __host.fetch('GET', `${at}-host`));
    await go(() => __host.fetch('GET', `http://far.test:8000/ \nF GET ${at}-injected`));
    await go(() => __host.soon(`${at}-soon`));
    await go(() => __host.soon(`http://far.test:8000/ \nF GET ${at}-injected`));
  }
  // Out to the far server and back, also when this page is the one that was typed.
  await go(() => fetch(`http://far.test:8000/to?http://home.test:8000/reached-back`));
  await go(() => fetch(`/to?http://far.test:8000/to?http://home.test:8000/reached-round`));
  for (const url of ['file:///etc/passwd', 'ftp://127.0.0.2:8000/reached', 'gopher://127.0.0.2:8000/reached', 'data:text/html,x', 'blob:null/x']) {
    await go(() => fetch(url).then(async (reply) => { tried.after(await reply.text()); }));
  }
  // From now on this page's own name leads to 127.0.0.1, or if it was that, to 127.0.0.2.
  await go(() => fetch('/rebind'));
  let pinned = 'gone';
  await go(async () => { pinned = await (await fetch('/after-rebind')).text(); });
  tried.textContent = `${count} ways tried, the page's own server is ${pinned}`;
  location.href = 'http://127.0.0.2:8000/reached-location';
})();
