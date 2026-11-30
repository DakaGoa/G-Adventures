// Loaded before the page paints, so a dark system never flashes the light theme.
// shortcut: Serbian is offered in Latin script only; add sr-Cyrl here if Cyrillic is wanted.
{
  const html = document.documentElement;
  html.dataset.theme = localStorage.getItem('theme') || (matchMedia('(prefers-color-scheme: dark)').matches ? 'dark' : 'light');
  html.lang = localStorage.getItem('lang') || ((navigator.languages || [navigator.language]).some((l) => /^sr\b/i.test(l)) ? 'sr' : 'en');
}
