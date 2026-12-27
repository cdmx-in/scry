(async () => {
  const { items } = await (await fetch('data.json')).json();
  document.title = 'Shop';
  document.getElementById('root').innerHTML =
    `<h1>Fruit</h1><ul>${items.map((name) => `<li><a href="fruit/${name}">${name}</a></li>`).join('')}</ul><p>{#1} is not a link`;
  history.pushState({}, '', '/js/elsewhere/');
})();
