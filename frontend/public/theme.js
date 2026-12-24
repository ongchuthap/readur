// Sets the theme before the first paint; ThemeProvider keeps this value. A file of its own, loaded
// by a plain blocking script in index.html: the server's Content-Security-Policy refuses scripts
// written in the page, and a module would run after the first paint.
(function () {
  var mode = null;
  try {
    mode = window.localStorage.getItem('themeMode');
  } catch (e) {}
  if (mode !== 'light' && mode !== 'dark') {
    try {
      mode = window.matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light';
    } catch (e) {
      mode = 'light';
    }
  }
  document.documentElement.dataset.theme = mode;
})();
